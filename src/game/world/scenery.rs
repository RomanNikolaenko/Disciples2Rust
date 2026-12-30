//! The map's scenery: the ground, the props (plants, rocks, bones…) standing on it, and the
//! frame around the tile under the pointer. How much of it there is follows the graphics
//! options (see [`SceneryDetail`]).
//!
//! What the lands and the props are is data shared by all maps (see [`Landscape`]); which
//! land each tile is and what stands where by hand, the map's file (see [`WorldMap`]). From
//! the two this module lays the ground and places what grows by itself: a hash of each
//! tile's position, the map's seed and the name of the places decides, so a map always looks
//! the same, and a tile's looks depend on nothing but its own land. What grows and its
//! shadow come and go with the land: converting tiles to another ([`Scenery::convert_land`])
//! repaints the ground around them, the change spreading out from its middle, and dresses
//! the plants and rocks there as the new land has them.
//!
//! Scale: model meters become tiles at [`METERS_PER_TILE`], and every kind has a size of
//! its own on top (maps show buildings larger than life).
//!
//! The ground is a grid over the map: the lands' surfaces, with soft contact shadows baked
//! under the props, away from the sun; on terrain without a surface (water, roads) a plain
//! color of its own, shown unlit. All of it is drawn instanced by the 3D layer; copies off
//! screen are skipped each frame, and as the camera zooms out the ordinary props thin out
//! (always the same ones, so nothing flickers).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use glam::{Mat4, Vec2, Vec3, Vec4Swizzles as _};

use super::lands::{LandMap, MAX_LANDS, TileRect};
use super::landscape::{Ground, Landscape, PropKind, Rule, Surface};
use super::map::{Terrain, TerrainMap};
use super::map_file::{HeightsConfig, PlacedProp, WorldMap};
use super::relief::Relief;
use super::snowstorms::Snowstorms;
use crate::engine::assets::{self, RgbaImage};
use crate::engine::model::fbx::{self, LoadOptions, TextureCache};
use crate::engine::model::{
    Joint, MeshPart, ModelError, ModelTexture, NodeTransform, SkeletonNode, SkinnedModel,
    SkinnedVertex,
};
use crate::engine::render::scene_renderer::{
    GroundDetail, GroundLayer, MAX_GROUND_LAYERS, ModelId, PropInstance, SceneCamera, SceneFrame,
    SceneRenderer, SceneView, Snowstorm,
};
use crate::engine::scene::iso_camera::IsoCamera;
use crate::game::settings::quality::SceneryDetail;

/// Model meters per map tile.
pub(crate) const METERS_PER_TILE: f32 = 6.0;
/// World units over which the map fades to black at its edges.
const EDGE_FADE: f32 = 3.0;
/// Props stand at least this far (tiles) inside the map: nearer, where the map fades to
/// black, they would loom over the dark around it.
pub(super) const PROP_EDGE_MARGIN: f32 = 1.0;
/// Texels per tile of the ground surfaces' weight maps.
const WEIGHT_TEXELS: usize = 8;
/// How fast (tiles per second) a change of land spreads out from its middle, and how
/// wide (tiles) the front over which the old ground turns into the new one is.
const SPREAD_SPEED: f32 = 6.0;
const SPREAD_BAND: f32 = 1.5;
/// Ambient light of the map: low, for a darker, more dramatic look.
const AMBIENT: f32 = 0.3;
/// Zoom (screen pixels per world unit) from which every prop is drawn, and the share
/// still drawn at [`THIN_ZOOM_FAR`] and below.
const FULL_ZOOM: f32 = 38.0;
const THIN_ZOOM_FAR: f32 = 22.0;
const THIN_SHARE: f32 = 0.4;
/// How many tiles a side the piece of ground is that tells how high a patch noise has to be
/// to cover a given share (see [`Patches`]).
const PATCH_SAMPLE: usize = 48;
/// How much darker the ground is at the foot of what is dug into it, and between which shares
/// of the shadow's radius, from its middle, that lifts.
const FOOT_SHADE: f32 = 0.55;
const FOOT: [f32; 2] = [0.42, 0.85];
/// The snow that lies on props (see `Rule::snow`), linear: a little brighter than
/// the snow land's ground, so that it stands out against it.
const SNOW_COLOR: [f32; 3] = [0.88, 0.96, 1.05];
/// The picture of the whole map (see [`Scenery::picture`]): texels a side of each tile
/// (they divide [`WEIGHT_TEXELS`]), how bright its colors are, and where its light comes
/// from (the map's north-west), so that the relief shows.
const PICTURE_TEXELS: usize = 4;
const PICTURE_LIGHT: f32 = 2.2;
const PICTURE_SUN: Vec3 = Vec3::new(-0.55, 0.75, -0.35);
/// The wind (for kinds that sway; its gusts and puffs drift across the map in
/// shaders/props.wgsl): the unit world (x, z) direction it blows towards (+x: from the
/// screen's upper left, where the sun is, as the camera starts, to its lower right); and
/// after how many seconds its clock starts over (a single jump in the motion, kept rare;
/// the shader's sines would lose precision on a clock left running for days).
const WIND: Vec2 = Vec2::new(1.0, 0.0);
const WIND_CYCLE: f32 = 3600.0;
/// The most flakes in one snowstorm.
const MAX_FLAKES: f32 = 20_000.0;

/// Towards the sun, world space: from the screen's upper left, about 45° up.
pub fn sun() -> Vec3 {
    Vec3::new(-0.7, 0.71, -0.1).normalize()
}

/// The relief `config` describes over `map`; flat without one, or when its height map
/// cannot be read (reported).
pub(super) fn build_relief(
    config: Option<&HeightsConfig>,
    map: &TerrainMap,
    assets_dir: &Path,
) -> Relief {
    let (width, height) = (map.width(), map.height());
    let Some(config) = config else {
        return Relief::flat(width, height);
    };
    let maps: Result<Vec<_>, _> = config
        .maps
        .iter()
        .map(|map| assets::load_height(&assets_dir.join(map)))
        .collect();
    match maps {
        Ok(maps) => {
            let relief = Relief::new(width, height, &maps, config.floor, &config.hills);
            if relief.is_flat() {
                tracing::warn!("the relief's hills are all below its floor");
            } else {
                tracing::info!(
                    hills = config.hills.len(),
                    highest = relief.highest(),
                    "relief raised"
                );
            }
            relief
        }
        Err(error) => {
            tracing::error!("the map stays flat: {error}");
            Relief::flat(width, height)
        }
    }
}

/// One placed prop.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    kind: usize,
    /// Map point of its base.
    position: Vec2,
    /// Turn about +Y.
    turn: f32,
    /// Scale on top of the kind's size: across, and up.
    scale: Vec2,
    /// Color multiplier.
    tint: [f32; 3],
    /// How much snow lies on it (0..1, 0: none).
    snow: f32,
    /// The land it grows on (0-based); `None`: any.
    land: Option<usize>,
}

impl Placement {
    /// Its base on the ground of `relief`.
    fn base(&self, relief: &Relief) -> Vec3 {
        let (x, z) = (self.position.x, self.position.y);
        Vec3::new(x, relief.height(x, z), z)
    }

    fn world_from_model(&self, kinds: &[PropKind], relief: &Relief) -> Mat4 {
        let kind = &kinds[self.kind];
        let size = kind.size / METERS_PER_TILE;
        Mat4::from_translation(self.base(relief))
            * Mat4::from_rotation_y(self.turn)
            * Mat4::from_scale(Vec3::new(self.scale.x, self.scale.y, self.scale.x) * size)
            * Mat4::from_translation(Vec3::NEG_Y * kind.sink)
    }

    /// The contact shadow it casts while it stands.
    fn shadow(&self, kinds: &[PropKind]) -> Shadow {
        let kind = &kinds[self.kind];
        Shadow {
            at: self.position,
            radius: kind.shadow * kind.size * self.scale.x,
            dug_in: kind.sink > 0.0 && kind.sway <= 0.0,
        }
    }
}

/// A soft contact shadow on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shadow {
    /// The map point of what casts it.
    at: Vec2,
    /// Tiles; 0: none.
    radius: f32,
    /// Whether it goes into the ground, as rocks do: then the ground is darkest right where
    /// it does, all around it.
    dug_in: bool,
}

impl Shadow {
    /// The disc it darkens, shifted away from the sun: its middle and radius in the
    /// texels of an image with `texels` of them a tile.
    fn disc(&self, texels: f32) -> (Vec2, f32) {
        let away = -Vec2::new(sun().x, sun().z).normalize_or_zero();
        (
            (self.at + away * self.radius * 0.45) * texels,
            self.radius * texels,
        )
    }

    /// The texels of a `width` x `height` image it may darken.
    fn area(&self, texels: f32, width: usize, height: usize) -> TileRect {
        let (center, reach) = self.disc(texels);
        // The foot's shade is not shifted: it may reach past the disc towards the sun.
        let foot = if self.dug_in { FOOT[1] * reach } else { 0.0 };
        let least = (center - reach).min(self.at * texels - foot).floor();
        let most = (center + reach).max(self.at * texels + foot).ceil();
        let clamp = |value: f32, most: usize| value.clamp(0.0, most as f32) as usize;
        TileRect {
            x0: clamp(least.x, width),
            y0: clamp(least.y, height),
            x1: clamp(most.x, width),
            y1: clamp(most.y, height),
        }
    }
}

/// The contact shadows on the ground's surfaces: a white image over the whole map,
/// darkened under every prop that stands.
struct Shade {
    image: RgbaImage,
    /// Texels per tile.
    texels: f32,
    /// What changed since the last upload.
    stale: Option<TileRect>,
}

impl Shade {
    fn new(width: u32, height: u32, map_size: Vec2, shadows: &[Shadow]) -> Self {
        let mut image = RgbaImage::solid(width, height, [255; 4]);
        let texels = width as f32 / map_size.x.max(1.0);
        bake_shadows(&mut image, texels, shadows);
        Self {
            image,
            texels,
            stale: None,
        }
    }

    /// Bakes the texels of `changed` anew from `shadows`, all that lie on the map now.
    fn refresh(&mut self, changed: TileRect, shadows: impl Iterator<Item = Shadow>) {
        let (width, height) = (self.image.width as usize, self.image.height as usize);
        let area = TileRect {
            x0: changed.x0.min(width),
            y0: changed.y0.min(height),
            x1: changed.x1.min(width),
            y1: changed.y1.min(height),
        };
        if area.x0 >= area.x1 || area.y0 >= area.y1 {
            return;
        }
        for y in area.y0..area.y1 {
            self.image.pixels[(y * width + area.x0) * 4..(y * width + area.x1) * 4].fill(255);
        }
        for shadow in shadows {
            bake_shadow(&mut self.image, self.texels, shadow, area);
        }
        self.stale = Some(self.stale.map_or(area, |stale| stale.union(area)));
    }
}

/// A copy ready to draw: where it stands (for culling) and its instance.
#[derive(Debug, Clone, Copy)]
struct Prop {
    position: Vec3,
    instance: PropInstance,
    /// The ball around all of it: its middle, and its radius in tiles.
    middle: Vec3,
    extent: f32,
    /// 0 for props always drawn; otherwise drawn while the zoom's share is above it.
    rank: f32,
    /// The land it grows on (0-based); `None`: any.
    land: Option<usize>,
    /// What it casts while it stands.
    shadow: Shadow,
    /// Whether it stands now, and whether it will once a change of land has reached it.
    stands: bool,
    will_stand: bool,
}

impl Prop {
    /// The map point it stands on.
    fn ground_point(&self) -> Vec2 {
        Vec2::new(self.position.x, self.position.z)
    }
}

/// Copies of one kind.
struct Batch {
    model: ModelId,
    /// See [`PropKind::far`]; nearer as the graphics options have it.
    far: Vec<(ModelId, f32)>,
    props: Vec<Prop>,
}

impl Batch {
    /// The model drawn at `zoom`.
    fn model_at(&self, zoom: f32) -> ModelId {
        (self.far.iter())
            .find(|(_, below)| zoom < *below)
            .map_or(self.model, |(far, _)| *far)
    }
}

/// Whether something that grows on `land` stands at map point `at`: where more of the ground,
/// as it shows (its borders stray off the tiles), is of its land than of any other. So one
/// land's always stands, and a prop placed by hand is never missing.
fn grows_at(lands: Option<&LandMap>, land: Option<usize>, at: Vec2) -> bool {
    let (Some(land), Some(lands)) = (land, lands) else {
        return true;
    };
    let mut shares = [0.0; MAX_LANDS];
    lands.shares(at, &mut shares);
    let own = shares.get(land).copied().unwrap_or(0.0);
    let above = |share: &f32| *share > own;
    own > 0.0 && !shares.iter().any(above) && !shares[..land].contains(&own)
}

/// The map's lands, and the ground's weights following them.
struct Lands {
    map: LandMap,
    /// `None` without ground surfaces.
    weights: Option<GroundWeights>,
    /// A change of land on its way out from where it was made.
    spread: Option<Spread>,
}

/// A change of land spreading out from its middle: the ground turns from what it showed
/// to the new weights behind a front moving out at [`SPREAD_SPEED`].
struct Spread {
    /// Map point it spreads from.
    center: Vec2,
    /// Every tile whose ground may change.
    area: TileRect,
    /// How far (tiles) from `center` the change goes.
    reach: f32,
    elapsed: f32,
    /// What the ground showed when it started (with ground surfaces).
    from: Option<[RgbaImage; 2]>,
}

pub struct Scenery {
    /// The 3D models drawn instanced, each with its copies.
    batches: Vec<Batch>,
    /// `None` for maps without ground.
    lands: Option<Lands>,
    /// Every model uploaded, to free on leaving.
    uploaded: Vec<ModelId>,
    ground: Option<ModelId>,
    /// The shadows on the ground's surfaces; `None` without them.
    shade: Option<Shade>,
    map_size: Vec2,
    relief: Relief,
    /// See [`painted_terrain`].
    painted: RgbaImage,
    /// The share of a snowstorm's flakes that fly.
    flakes: f32,
    /// Seconds the wind has blown, starting over every [`WIND_CYCLE`].
    wind_time: f32,
    snowstorms: Option<Snowstorms>,
}

impl Scenery {
    /// Lays the ground of `map` as `landscape` has it, with what grows there and the props
    /// placed by hand (nothing grows on the tiles the map gives to figures and places), and
    /// loads and uploads their models.
    pub fn new(
        map: &WorldMap,
        landscape: &Landscape,
        detail: &SceneryDetail,
        assets_dir: &Path,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut SceneRenderer,
    ) -> Self {
        let started = std::time::Instant::now();
        let kinds = &landscape.kinds;
        let terrain = &map.terrain;
        let map_size = Vec2::new(terrain.width() as f32, terrain.height() as f32);
        let mut clear = map.taken_tiles();
        clear.extend_from_slice(&map.bare);
        let mut placements = place(terrain, map.seed, &clear, landscape, detail);
        placements.extend(map.props.iter().flat_map(|prop| dressed(prop, landscape)));
        placements.retain(|placement| {
            let inside = placement.position.min(map_size - placement.position);
            inside.min_element() >= PROP_EDGE_MARGIN
        });
        placements.sort_by_key(|placement| placement.kind);
        let relief = build_relief(map.heights.as_ref(), terrain, assets_dir);
        let land_map = (!landscape.ground.surfaces.is_empty()).then(|| map.lands.clone());

        // Models that share textures decode each once.
        let cache = TextureCache::default();
        let mut uploaded: Vec<ModelId> = Vec::new();
        let mut load = |file: &str, kind: &PropKind| {
            let path = assets_dir.join(file);
            let options = LoadOptions {
                cache: Some(&cache),
                look: kind.look.as_deref(),
                ..LoadOptions::default()
            };
            let loaded = fbx::load_with(&path, options).and_then(|model| {
                let id = if kind.blades {
                    scene.create_plant_model(device, queue, &model)
                } else {
                    scene.create_static_model(device, queue, &model)
                };
                match id {
                    Ok(id) => Ok((model, id)),
                    Err(problem) => Err(ModelError::Invalid { path, problem }),
                }
            });
            match loaded {
                Ok((model, id)) => {
                    uploaded.push(id);
                    Some((model, id))
                }
                Err(error) => {
                    tracing::error!("scenery model missing: {error}");
                    None
                }
            }
        };

        let mut batches: Vec<Batch> = Vec::new();
        for (kind, config) in kinds.iter().enumerate() {
            if !placements.iter().any(|placement| placement.kind == kind) {
                continue;
            }
            let Some((model, id)) = load(&config.model, config) else {
                continue;
            };
            let nearer = if config.sway > 0.0 {
                detail.plants_nearer
            } else {
                detail.things_nearer
            };
            let far = config
                .far
                .iter()
                .filter_map(|(file, below)| load(file, config).map(|(_, id)| (id, below * nearer)))
                .collect();
            // Swaying kinds bend about their base, the model standing on its origin;
            // their top's height (model units) scales the bend.
            let bounds = model.bounds();
            let top = bounds.max.y;
            let middle = (bounds.min + bounds.max) / 2.0;
            let farthest = (model.rest_pose_vertices().iter())
                .map(|vertex| Vec3::from(vertex.position).distance(middle))
                .fold(0.0, f32::max);
            let size = kinds[kind].size / METERS_PER_TILE;
            let of_kind = placements.iter().filter(|placement| placement.kind == kind);
            batches.push(Batch {
                model: id,
                far,
                props: of_kind
                    .map(|placement| {
                        let stands =
                            grows_at(land_map.as_ref(), placement.land, placement.position);
                        let reach = kinds[kind].sway * top * size * placement.scale.y;
                        let largest = placement.scale.max_element();
                        let [r, g, b] = placement.tint;
                        let world_from_model = placement.world_from_model(kinds, &relief);
                        let instance = PropInstance::new(world_from_model, [r, g, b, 0.0])
                            .swaying(reach, wind_phase(placement.position), top)
                            .dug_in(kinds[kind].sink, top)
                            .under_snow(placement.snow, SNOW_COLOR);
                        Prop {
                            position: placement.base(&relief),
                            instance: if config.blades {
                                instance.by_blades()
                            } else {
                                instance
                            },
                            middle: world_from_model.transform_point3(middle),
                            extent: farthest * size * largest + reach,
                            rank: thinning_rank(placement, kinds),
                            land: placement.land,
                            shadow: placement.shadow(kinds),
                            stands,
                            will_stand: stands,
                        }
                    })
                    .collect(),
            });
        }

        let painted = painted_terrain(terrain);
        // The ground's surfaces, following the lands.
        let mut weights = None;
        let mut shade = None;
        if let Some(land_map) = &land_map {
            let standing: Vec<Shadow> = (batches.iter().flat_map(|batch| &batch.props))
                .filter(|prop| prop.stands)
                .map(|prop| prop.shadow)
                .collect();
            // One texture holds the whole map's.
            let longest = terrain.width().max(terrain.height()).max(1);
            let most = device.limits().max_texture_dimension_2d as usize;
            let cast = detail.shade_texels.map(|texels| {
                // (Fewer on a map too large for the GPU.)
                let texels = texels.min(most / longest).max(1);
                let sides = [terrain.width(), terrain.height()];
                let [width, height] = sides.map(|tiles| (tiles * texels) as u32);
                Shade::new(width, height, map_size, &standing)
            });
            let unshaded = RgbaImage::solid(1, 1, [255; 4]);
            let mut built = GroundWeights::new(terrain, map.seed, &landscape.ground, land_map);
            if let Some(colors) = set_ground_surfaces(
                &landscape.ground,
                &built.images,
                cast.as_ref().map_or(&unshaded, |cast| &cast.image),
                assets_dir,
                device,
                queue,
                scene,
            ) {
                built.colors = colors;
                weights = Some(built);
                shade = cast;
            }
        }
        let ground = match ground_model(&relief, map_size, painted.clone())
            .and_then(|model| scene.create_static_model(device, queue, &model))
        {
            Ok(id) => Some(id),
            Err(problem) => {
                tracing::error!("the ground cannot be built: {problem}");
                None
            }
        };
        tracing::info!(
            props = placements.len(),
            ms = started.elapsed().as_millis(),
            "scenery placed"
        );
        Self {
            batches,
            lands: land_map.map(|map| Lands {
                map,
                weights,
                spread: None,
            }),
            uploaded,
            ground,
            shade,
            map_size,
            relief,
            painted,
            flakes: detail.flakes,
            wind_time: 0.0,
            snowstorms: landscape.snowstorms.clone().map(|rules| {
                // Other places each time the map is opened.
                let seed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(1, |time| time.as_nanos() as u64);
                Snowstorms::new(rules, seed)
            }),
        }
    }

    /// The ground's heights.
    pub fn relief(&self) -> &Relief {
        &self.relief
    }

    /// The map's lands; `None` for maps without ground.
    pub fn lands(&self) -> Option<&LandMap> {
        self.lands.as_ref().map(|lands| &lands.map)
    }

    /// Gives `land` (0-based) the tiles within `radius` tiles of `tile` (see
    /// [`LandMap::convert`]): the ground around them changes too, spreading out from
    /// `tile` over the next frames ([`Self::update`]). A change still spreading goes on
    /// from what the ground shows. False if nothing changed.
    pub fn convert_land(&mut self, tile: (usize, usize), radius: f32, land: usize) -> bool {
        let Some(lands) = &mut self.lands else {
            return false;
        };
        let Some(changed) = lands.map.convert(tile, radius, land) else {
            return false;
        };
        let margin = lands.map.reach();
        let around = changed.grown(margin, lands.map.width(), lands.map.height());
        let area = match &lands.spread {
            Some(spread) => spread.area.union(around),
            None => around,
        };
        let from = lands.weights.as_mut().map(|weights| {
            let shown = weights.shown.clone();
            weights.refresh(&lands.map, around);
            shown
        });
        for prop in self.batches.iter_mut().flat_map(|batch| &mut batch.props) {
            prop.will_stand = grows_at(Some(&lands.map), prop.land, prop.ground_point());
        }
        let center = Vec2::new(tile.0 as f32, tile.1 as f32) + 0.5;
        // Far enough for the converted tiles and the ground their land spreads onto.
        let reach = [
            (area.x0, area.y0),
            (area.x1, area.y0),
            (area.x0, area.y1),
            (area.x1, area.y1),
        ]
        .into_iter()
        .map(|(x, y)| center.distance(Vec2::new(x as f32, y as f32)))
        .fold(0.0f32, f32::max);
        lands.spread = Some(Spread {
            center,
            area,
            reach,
            elapsed: 0.0,
            from,
        });
        true
    }

    /// Moves the wind and a change of land (see [`Self::convert_land`]) on by `dt`
    /// seconds.
    pub fn update(&mut self, dt: f32) {
        if dt.is_finite() {
            self.wind_time = (self.wind_time + dt.max(0.0)) % WIND_CYCLE;
        }
        let Some(lands) = &mut self.lands else {
            return;
        };
        if let Some(snowstorms) = &mut self.snowstorms {
            snowstorms.update(dt, &lands.map, WIND);
        }
        let Some(spread) = &mut lands.spread else {
            return;
        };
        spread.elapsed += dt.max(0.0);
        let front = spread.elapsed * SPREAD_SPEED;
        let done = front >= spread.reach + SPREAD_BAND;
        if let (Some(weights), Some(from)) = (&mut lands.weights, &spread.from) {
            let progress = (!done).then_some((spread.center, front));
            weights.show_spread(from, spread.area, progress);
        }
        // What grows there comes and goes as the front passes, its shadow with it.
        let mut changed: Option<TileRect> = None;
        for prop in self.batches.iter_mut().flat_map(|batch| &mut batch.props) {
            let reached = done || prop.ground_point().distance(spread.center) <= front;
            if !reached || prop.stands == prop.will_stand {
                continue;
            }
            prop.stands = prop.will_stand;
            if let Some(shade) = self.shade.as_ref().filter(|_| prop.shadow.radius > 0.0) {
                let (width, height) = (shade.image.width as usize, shade.image.height as usize);
                let area = prop.shadow.area(shade.texels, width, height);
                changed = Some(changed.map_or(area, |changed| changed.union(area)));
            }
        }
        if done {
            lands.spread = None;
        }
        if let (Some(shade), Some(changed)) = (&mut self.shade, changed) {
            let standing = (self.batches.iter().flat_map(|batch| &batch.props))
                .filter(|prop| prop.stands)
                .map(|prop| prop.shadow);
            shade.refresh(changed, standing);
        }
    }

    /// Whether a change of land is still spreading (see [`Self::convert_land`]).
    pub fn is_changing(&self) -> bool {
        self.lands
            .as_ref()
            .is_some_and(|lands| lands.spread.is_some())
    }

    /// The whole map seen from above as a small picture (opaque sRGB, its rows from the
    /// north): the ground's colors as the lands lie now, lit so that the relief shows.
    pub fn picture(&self) -> RgbaImage {
        let mut picture = self.painted.clone();
        let sun = PICTURE_SUN.normalize();
        let weights = self.lands.as_ref().and_then(|lands| lands.weights.as_ref());
        let width = picture.width as usize;
        for (index, pixel) in picture.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index % width, index / width);
            let at = (Vec2::new(x as f32, y as f32) + 0.5) / PICTURE_TEXELS as f32;
            let painted = Vec3::from_array(
                [0, 1, 2].map(|c| assets::srgb_to_linear(f32::from(pixel[c]) / 255.0)),
            );
            let color = weights.map_or(painted, |weights| weights.color_at(at, painted));
            // Flat ground keeps its color.
            let light = self.relief.normal(at.x, at.y).dot(sun) / sun.y;
            let lit = color * PICTURE_LIGHT * light.clamp(0.3, 1.8);
            for (channel, value) in pixel.iter_mut().zip(lit.to_array()) {
                *channel = (assets::linear_to_srgb(value.clamp(0.0, 1.0)) * 255.0).round() as u8;
            }
            pixel[3] = 255;
        }
        picture
    }

    /// Uploads what the ground shows if it changed since the last upload; true if it did.
    pub fn upload(&mut self, queue: &wgpu::Queue, scene: &mut SceneRenderer) -> bool {
        if let Some(shade) = &mut self.shade
            && let Some(TileRect { x0, y0, x1, y1 }) = shade.stale.take()
            && let Err(problem) = scene.update_ground_shade(queue, &shade.image, [x0, y0], [x1, y1])
        {
            tracing::error!("the shadows cannot follow the lands: {problem}");
        }
        let Some(weights) = self
            .lands
            .as_mut()
            .and_then(|lands| lands.weights.as_mut())
            .filter(|weights| weights.stale)
        else {
            return false;
        };
        weights.stale = false;
        let [low, high] = &weights.shown;
        if let Err(problem) = scene.update_ground_weights(queue, [low, high]) {
            tracing::error!("the ground cannot follow the lands: {problem}");
        }
        true
    }

    /// What the frame's view and light owe to `camera`.
    pub fn seen_by(camera: &IsoCamera) -> SceneCamera {
        let light_from_world = camera.view_rotation();
        let eye = camera.eye_direction();
        SceneCamera {
            clip_from_world: camera.clip_from_world(),
            light_from_world,
            sight_slant: Vec2::new(eye.x, eye.z) / eye.y,
            light_direction: light_from_world.transform_vector3(sun()),
        }
    }

    /// Sets the frame's view and light for `camera` and queues the ground and the props on
    /// screen.
    pub fn draw(&self, camera: &IsoCamera, frame: &mut SceneFrame) {
        let seen = Self::seen_by(camera);
        let clip_from_world = seen.clip_from_world;
        frame.view = SceneView {
            clip_from_world,
            light_from_world: seen.light_from_world,
            map_size: self.map_size,
            edge_fade: EDGE_FADE,
            sight_slant: seen.sight_slant,
            wind: WIND,
            wind_time: self.wind_time,
            snowstorm: self.snowstorm(camera.zoom()),
            // The screen that keeps the marks, the fog of war and the reach adds them.
            ..SceneView::default()
        };
        frame.light.direction = seen.light_direction;
        frame.light.ambient = AMBIENT;

        let unlit = [1.0, 1.0, 1.0, 1.0];
        if let Some(ground) = self.ground {
            frame.push_ground(ground, PropInstance::new(Mat4::IDENTITY, unlit));
        }

        // On screen, any of it.
        let viewport = camera.viewport();
        let visible = |prop: &Prop| {
            let clip = clip_from_world * prop.middle.extend(1.0);
            let ndc = clip.xy() / clip.w;
            let x = (ndc.x + 1.0) / 2.0 * viewport.x;
            let y = (1.0 - ndc.y) / 2.0 * viewport.y;
            let margin = prop.extent * camera.zoom() + 1.0;
            x > -margin && x < viewport.x + margin && y > -margin && y < viewport.y + margin
        };
        let share = thinning_share(camera.zoom());
        for batch in &self.batches {
            frame.push_props(
                batch.model_at(camera.zoom()),
                batch
                    .props
                    .iter()
                    .filter(|prop| prop.stands && prop.rank < share && visible(prop))
                    .map(|prop| prop.instance),
            );
        }
    }

    /// The snowstorm that blows now, for a camera at `zoom`.
    fn snowstorm(&self, zoom: f32) -> Option<Snowstorm> {
        let snowstorms = self.snowstorms.as_ref()?;
        let storm = snowstorms.storm()?;
        let tiles = std::f32::consts::PI * storm.radius * storm.radius;
        Some(Snowstorm {
            center: storm.center,
            ground: self.relief.height(storm.center.x, storm.center.y),
            radius: storm.radius,
            strength: storm.strength(),
            age: storm.age,
            flakes: (tiles * snowstorms.rules().flakes * self.flakes).min(MAX_FLAKES) as u32,
            zoom,
        })
    }

    /// Frees the GPU copies of the models.
    pub fn release(&self, scene: &mut SceneRenderer) {
        scene.clear_ground_detail();
        for model in self.uploaded.iter().chain(&self.ground) {
            scene.release_model(*model);
        }
    }
}

/// The seed of what is called by `name` (a seed too) on a map with `seed` of its own.
fn on_map(name: u32, seed: u32) -> u32 {
    name ^ seed.wrapping_mul(0x9e37_79b1)
}

/// Patches: ground covered in part, in noise-shaped stretches.
struct Patches {
    /// Tiles about each.
    size: f32,
    seed: u32,
    /// What the noise is above inside them, and how far around that they thin out; `None`:
    /// they cover all of the ground.
    threshold: Option<(f32, f32)>,
}

impl Patches {
    /// Patches about `size` tiles wide that cover `cover` (0..1) of the ground, thinning out
    /// over `edge` (0..1) at their rims. The noise's level for that share is told by a piece
    /// of ground that is the same for every map, not by the map at hand: a patch then never
    /// moves when something changes elsewhere.
    fn new(cover: f32, size: f32, edge: f32, seed: u32) -> Self {
        let threshold = (cover < 1.0).then(|| {
            let mut sample: Vec<f32> = (0..PATCH_SAMPLE * PATCH_SAMPLE)
                .map(|index| {
                    let tile =
                        Vec2::new((index % PATCH_SAMPLE) as f32, (index / PATCH_SAMPLE) as f32);
                    patch_noise((tile + 0.5) / size, seed)
                })
                .collect();
            sample.sort_by(f32::total_cmp);
            let rank = ((1.0 - cover) * (sample.len() - 1) as f32).round() as usize;
            let level = if cover > 0.0 {
                sample[rank.min(sample.len() - 1)]
            } else {
                f32::INFINITY
            };
            // The noise spans about 0.25 around the level; `edge` 1 fades over it.
            (level, (edge * 0.25).max(1e-3))
        });
        Self {
            size,
            seed,
            threshold,
        }
    }

    /// How much of them (0..1) lies at map point `at`.
    fn at(&self, at: Vec2) -> f32 {
        self.threshold.map_or(1.0, |(level, soft)| {
            if level.is_infinite() {
                return 0.0;
            }
            let noise = patch_noise(at / self.size, self.seed);
            smoothstep(level - soft, level + soft, noise)
        })
    }
}

/// What grows by itself on `map`: each rule of `landscape` on each tile of its terrain but
/// those of `clear`, decided by a hash of the tile, the rule's places and the map's `seed`.
/// Every land's plants are placed on every tile; those of its own land stand. `detail` says
/// what share of them there is, the rest always in the same places; what covers a tile like
/// a lawn is there whole.
fn place(
    map: &TerrainMap,
    seed: u32,
    clear: &[(usize, usize)],
    landscape: &Landscape,
    detail: &SceneryDetail,
) -> Vec<Placement> {
    let kinds = &landscape.kinds;
    // Plants stand where something sways on any land: on another they are dead and still.
    let sways = |rule: &Rule| (rule.kinds.iter()).any(|&kind| kinds[kind].sway > 0.0);
    let plants =
        |places: u32| (landscape.rules.iter()).any(|rule| rule.places == places && sways(rule));
    let rules: Vec<(&Rule, u32, Patches, f32)> = (landscape.rules.iter())
        .map(|rule| {
            let places = on_map(rule.places, seed);
            let patches = Patches::new(rule.cover, rule.patch, rule.edge, places);
            let share = if rule.even {
                1.0
            } else if plants(rule.places) {
                detail.vegetation
            } else {
                detail.objects
            };
            (rule, places, patches, share)
        })
        .collect();
    let mut out = Vec::new();
    for y in 0..map.height() {
        for x in 0..map.width() {
            if clear.contains(&(x, y)) {
                continue;
            }
            let Some(terrain) = map.get(x, y) else {
                continue;
            };
            for (rule, places, patches, share) in &rules {
                if rule.terrain != terrain {
                    continue;
                }
                let h = |n: u32| hash(x, y, places.wrapping_add(n));
                let tile = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                if h(0) >= rule.chance * patches.at(tile) {
                    continue;
                }
                let stray = Vec2::new(h(2) - 0.5, h(3) - 0.5) * 2.0 * rule.stray;
                let middle = tile + stray;
                let rows = (rule.per_tile as f32).sqrt().round().max(1.0) as u32;
                let copies = if rule.even {
                    rows * rows
                } else {
                    rule.per_tile as u32
                };
                for copy in 0..copies {
                    let n = 10 + copy * 10;
                    // (Never quite 1, so a whole share leaves nothing out.)
                    if h(n + 9) * 0.999 >= *share {
                        continue;
                    }
                    let shake = Vec2::new(h(n) - 0.5, h(n + 1) - 0.5) * rule.spread;
                    let from_middle = if rule.even {
                        // Its own cell of the tile, shaken within it.
                        let cell = Vec2::new((copy % rows) as f32, (copy / rows) as f32);
                        (cell + 0.5 + shake * 2.0) / rows as f32 - 0.5
                    } else if rule.per_tile > 1 {
                        // Spread around the tile's middle, then shaken.
                        let angle =
                            std::f32::consts::TAU * (copy as f32 / rule.per_tile as f32 + h(1));
                        Vec2::new(angle.cos(), angle.sin()) * rule.spread * 0.6 + shake
                    } else {
                        shake
                    };
                    let kind = rule.kinds
                        [((h(n + 2) * rule.kinds.len() as f32) as usize).min(rule.kinds.len() - 1)];
                    let turn = match kinds.get(kind) {
                        Some(found) if found.faces_road => facing_road(map, x, y),
                        _ => None,
                    }
                    .unwrap_or_else(|| h(n + 3) * std::f32::consts::TAU);
                    let lerp = |range: [f32; 2], t: f32| range[0] + (range[1] - range[0]) * t;
                    let across = lerp(rule.size, h(n + 4));
                    let up = across * lerp(rule.stretch, h(n + 5));
                    let bright = lerp(rule.tint, h(n + 6));
                    let snow = if h(n + 7) < rule.snow {
                        lerp(rule.snow_depth, h(n + 8))
                    } else {
                        0.0
                    };
                    out.push(Placement {
                        kind,
                        position: middle + from_middle,
                        turn,
                        scale: Vec2::new(across, up),
                        tint: rule.color.map(|c| c * bright),
                        snow,
                        land: Some(rule.land),
                    });
                }
            }
        }
    }
    out
}

/// A prop placed by hand, as it stands on each land (see [`PlacedProp`]): where a land grows
/// the same model in one of its looks, in that look and coloring; the same everywhere if none
/// does, or if the map names the look.
fn dressed(prop: &PlacedProp, landscape: &Landscape) -> Vec<Placement> {
    let kinds = &landscape.kinds;
    let as_it_is = |land: Option<usize>| Placement {
        kind: prop.kind,
        position: prop.at,
        turn: prop.turn,
        scale: Vec2::splat(prop.size),
        tint: [1.0; 3],
        snow: 0.0,
        land,
    };
    // The land's rule, and the kind it grows this model as.
    let grown_on = |land: usize| {
        (landscape.rules.iter().filter(|rule| rule.land == land)).find_map(|rule| {
            let same = |kind: &&usize| kinds[**kind].own == prop.kind;
            Some((rule, *rule.kinds.iter().find(same)?))
        })
    };
    let lands = 0..landscape.lands.len();
    if kinds[prop.kind].own != prop.kind || lands.clone().all(|land| grown_on(land).is_none()) {
        return vec![as_it_is(None)];
    }
    let place = prop.at.max(Vec2::ZERO).as_uvec2();
    let roll = hash(place.x as usize, place.y as usize, 400);
    let middle = |range: [f32; 2]| (range[0] + range[1]) / 2.0;
    lands
        .map(|land| match grown_on(land) {
            Some((rule, kind)) => Placement {
                kind,
                tint: rule.color.map(|c| c * middle(rule.tint)),
                snow: if roll < rule.snow {
                    middle(rule.snow_depth)
                } else {
                    0.0
                },
                ..as_it_is(Some(land))
            },
            None => as_it_is(Some(land)),
        })
        .collect()
}

/// The map from above in the plain colors of its terrain (sRGB), [`PICTURE_TEXELS`] a side of
/// each tile: what shows where no surface of the lands lies.
fn painted_terrain(map: &TerrainMap) -> RgbaImage {
    let (width, height) = (map.width() * PICTURE_TEXELS, map.height() * PICTURE_TEXELS);
    let pixels = (0..width * height)
        .flat_map(|texel| {
            let (x, y) = (
                texel % width / PICTURE_TEXELS,
                texel / width / PICTURE_TEXELS,
            );
            let [r, g, b] = match map.get(x, y) {
                Some(Terrain::Water) => [38, 62, 84],
                Some(Terrain::Forest) => [48, 66, 40],
                Some(Terrain::Hills) => [92, 88, 66],
                Some(Terrain::Mountains) => [96, 92, 88],
                Some(Terrain::Road) => [118, 100, 76],
                Some(Terrain::Bridge) => [104, 82, 58],
                Some(Terrain::Fields) => [126, 112, 60],
                Some(Terrain::Village) => [110, 96, 76],
                Some(Terrain::Plains) | None => [70, 90, 60],
            };
            [r, g, b, 255]
        })
        .collect();
    RgbaImage {
        width: width as u32,
        height: height as u32,
        pixels,
    }
}

/// A number in 0..1 from a tile and a salt.
fn hash(x: usize, y: usize, salt: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ salt.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// The share of the thinnable props drawn at `zoom`: all of them from [`FULL_ZOOM`] in,
/// [`THIN_SHARE`] from [`THIN_ZOOM_FAR`] out.
fn thinning_share(zoom: f32) -> f32 {
    let t = ((zoom - THIN_ZOOM_FAR) / (FULL_ZOOM - THIN_ZOOM_FAR)).clamp(0.0, 1.0);
    // Just above 1 when fully zoomed in, so every rank (below 1) passes.
    THIN_SHARE + (1.0001 - THIN_SHARE) * t
}

/// The phase (radians, 0..2π) a prop standing at map point `position` sways in, so two
/// bushes of one kind side by side never swing in step (the gusts reaching them already
/// differ, see shaders/props.wgsl).
fn wind_phase(position: Vec2) -> f32 {
    let roll = hash(
        (position.x * 16.0) as usize,
        (position.y * 16.0) as usize,
        300,
    );
    roll * std::f32::consts::TAU
}

/// When a prop thins out (see [`Prop::rank`]): kinds always drawn never, the others by
/// a hash of where they stand.
fn thinning_rank(placement: &Placement, kinds: &[PropKind]) -> f32 {
    if kinds[placement.kind].always_drawn {
        return 0.0;
    }
    let roll = hash(
        (placement.position.x * 16.0) as usize,
        (placement.position.y * 16.0) as usize,
        200,
    );
    roll * 0.999
}

/// The turn that faces a building's front (+Z) towards a road or bridge beside it.
fn facing_road(map: &TerrainMap, x: usize, y: usize) -> Option<f32> {
    let sides = [(0i64, 1i64), (1, 0), (0, -1), (-1, 0)];
    sides.into_iter().find_map(|(dx, dy)| {
        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
        if nx < 0 || ny < 0 {
            return None;
        }
        let terrain = map.get(nx as usize, ny as usize)?;
        matches!(terrain, Terrain::Road | Terrain::Bridge).then(|| (dx as f32).atan2(dy as f32))
    })
}

/// Loads the ground's surfaces and hands them to the 3D layer with where each lies; on
/// failure the ground keeps the plain colors of its terrain. True when the surfaces are in place.
fn set_ground_surfaces(
    config: &Ground,
    weights: &[RgbaImage; 2],
    shade: &RgbaImage,
    assets_dir: &Path,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut SceneRenderer,
) -> Option<Vec<Vec3>> {
    let (images, fine) = match load_ground_images(config, assets_dir) {
        Ok(images) => images,
        Err(problem) => {
            tracing::error!("the ground stays plain: {problem}");
            return None;
        }
    };
    let layers: Vec<GroundLayer<'_>> = images
        .iter()
        .zip(&config.surfaces)
        .map(|((color, normal), layer)| GroundLayer {
            color,
            normal,
            size: layer.size,
            depth: layer.depth,
            turn: layer.turn,
            glow: layer.glow,
            drift: layer.drift,
            mist: layer.mist,
            grain: layer.grain,
        })
        .collect();
    let [low, high] = weights;
    let detail = GroundDetail {
        layers: &layers,
        fine: fine.as_ref(),
        weights: [low, high],
        shade,
        brightness: config.brightness,
        relief: config.relief,
    };
    match scene.set_ground_detail(device, queue, &detail) {
        Ok(()) => Some(
            layers
                .iter()
                .map(|layer| mean_color(layer.color) * config.brightness)
                .collect(),
        ),
        Err(problem) => {
            tracing::error!("the ground stays plain: {problem}");
            None
        }
    }
}

/// An sRGB image's mean color, linear; every few pixels are enough for it.
pub(super) fn mean_color(image: &RgbaImage) -> Vec3 {
    const STEP: usize = 97;
    let mut sum = Vec3::ZERO;
    let mut count = 0.0f32;
    for pixel in image.pixels.as_chunks::<4>().0.iter().step_by(STEP) {
        sum += Vec3::from_array(
            [0, 1, 2].map(|c| assets::srgb_to_linear(f32::from(pixel[c]) / 255.0)),
        );
        count += 1.0;
    }
    sum / count.max(1.0)
}

/// A ground surface's color and normal map.
type SurfaceImages = (RgbaImage, RgbaImage);

/// Every surface's color and normal map and the fine texture, decoded side by side and
/// brought to the first color map's size (the GPU keeps them in arrays of one size).
fn load_ground_images(
    config: &Ground,
    assets_dir: &Path,
) -> Result<(Vec<SurfaceImages>, Option<RgbaImage>), String> {
    let started = std::time::Instant::now();
    let load = |path: &str| assets::load_rgba(&assets_dir.join(path)).map_err(|e| e.to_string());
    let (loaded, fine) = std::thread::scope(|scope| {
        let fine = (config.fine.as_ref()).map(|path| scope.spawn(move || load(path)));
        let workers: Vec<_> = config
            .surfaces
            .iter()
            .map(|layer| {
                scope.spawn(move || -> Result<SurfaceImages, String> {
                    let mut color = load(&layer.color)?;
                    adjust_color(&mut color, layer.saturation, layer.tint);
                    Ok((color, load(&layer.normal)?))
                })
            })
            .collect();
        let failed = || "a ground texture failed to decode".to_string();
        let loaded = workers
            .into_iter()
            .map(|worker| worker.join().unwrap_or_else(|_| Err(failed())))
            .collect::<Result<Vec<_>, String>>()?;
        let fine = fine
            .map(|worker| worker.join().unwrap_or_else(|_| Err(failed())))
            .transpose()?;
        Ok::<_, String>((loaded, fine))
    })?;
    let Some((first, _)) = loaded.first() else {
        return Err("no ground layers".into());
    };
    let (width, height) = (first.width, first.height);
    let fitted = loaded
        .into_iter()
        .map(|(color, normal)| (fit(color, width, height), fit(normal, width, height)))
        .collect();
    tracing::info!(
        layers = config.surfaces.len(),
        ms = started.elapsed().as_millis(),
        "ground surfaces decoded"
    );
    let fine = fine.map(|image| fit(image, width, height));
    Ok((fitted, fine))
}

/// Changes an sRGB image's colors in linear light: towards gray by `saturation` (1
/// keeps them, 0 is gray of the same brightness), then times `tint`. Alpha unchanged.
fn adjust_color(image: &mut RgbaImage, saturation: f32, tint: [f32; 3]) {
    if saturation == 1.0 && tint == [1.0; 3] {
        return;
    }
    /// Steps of the linear → sRGB table: fine enough to round-trip every stored value.
    const STEPS: usize = 4096;
    let decode: [f32; 256] = std::array::from_fn(|value| {
        let c = value as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let encode: Vec<u8> = (0..=STEPS)
        .map(|step| {
            let c = step as f32 / STEPS as f32;
            let e = if c <= 0.003_130_8 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (e * 255.0).round() as u8
        })
        .collect();
    for pixel in image.pixels.as_chunks_mut::<4>().0 {
        let rgb = [0, 1, 2].map(|c| decode[usize::from(pixel[c])]);
        let luma = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        for c in 0..3 {
            let value = (luma + (rgb[c] - luma) * saturation) * tint[c];
            pixel[c] = encode[(value.clamp(0.0, 1.0) * STEPS as f32).round() as usize];
        }
    }
}

/// `image` scaled to `width` x `height` (unchanged if it already is).
fn fit(image: RgbaImage, width: u32, height: u32) -> RgbaImage {
    if (image.width, image.height) == (width, height) {
        return image;
    }
    tracing::warn!(
        "a ground texture is {}x{}, scaled to {width}x{height}",
        image.width,
        image.height
    );
    let Some(buffer) = image::RgbaImage::from_raw(image.width, image.height, image.pixels) else {
        return RgbaImage::solid(width, height, [128, 128, 255, 255]);
    };
    let scaled = image::DynamicImage::ImageRgba8(buffer)
        .resize_exact(width, height, image::imageops::FilterType::Triangle)
        .to_rgba8();
    RgbaImage {
        width,
        height,
        pixels: scaled.into_raw(),
    }
}

/// Where each ground surface lies (see [`GroundDetail::weights`]), kept so that it can
/// follow the lands when they change. In each land its layers are painted in turn, each
/// covering its share of its terrains' area in noise-shaped patches over the layers before
/// it, and neighbouring lands blend across their seams (see [`LandMap::shares`]). No layer
/// lies on terrain none names (its plain color shows there). Softened across tile borders.
struct GroundWeights {
    /// Texels across and down: [`WEIGHT_TEXELS`] per tile.
    width: usize,
    height: usize,
    /// Each layer's land.
    layer_lands: Vec<usize>,
    /// How much each layer lies on each texel before the lands share them out.
    amounts: Vec<Vec<f32>>,
    /// The weights before softening.
    raw: Vec<[f32; MAX_GROUND_LAYERS]>,
    /// The weights: layers 0..4 in the first image's r, g, b, a, 4..8 in the second's.
    images: [RgbaImage; 2],
    /// What the ground shows: the weights, or on the way to them while a change of land
    /// spreads (see [`Spread`]); and whether it changed since it was uploaded.
    shown: [RgbaImage; 2],
    stale: bool,
    /// Each layer's mean color, linear (see [`Self::color_at`]).
    colors: Vec<Vec3>,
}

/// The middle of weight texel (`x`, `y`), in tiles.
fn texel_point(x: usize, y: usize) -> Vec2 {
    (Vec2::new(x as f32, y as f32) + 0.5) / WEIGHT_TEXELS as f32
}

impl GroundWeights {
    /// The weights of `ground`'s layers over `map`, of the given `seed`, shared out among
    /// `lands`.
    fn new(map: &TerrainMap, seed: u32, ground: &Ground, lands: &LandMap) -> Self {
        let layers = &ground.surfaces[..ground.surfaces.len().min(MAX_GROUND_LAYERS)];
        let (width, height) = (map.width() * WEIGHT_TEXELS, map.height() * WEIGHT_TEXELS);
        let texels = width * height;
        // Every texel's middle, in tiles, and its terrain.
        let tiles: Vec<Vec2> = (0..texels)
            .map(|texel| texel_point(texel % width, texel / width))
            .collect();
        let terrain: Vec<Option<Terrain>> = (0..texels)
            .map(|texel| map.get(texel % width / WEIGHT_TEXELS, texel / width / WEIGHT_TEXELS))
            .collect();
        let amounts: Vec<Vec<f32>> = (layers.iter())
            .map(|layer| layer_amounts(layer, seed, &terrain, &tiles))
            .collect();
        let empty = RgbaImage::solid(width as u32, height as u32, [0; 4]);
        let mut weights = Self {
            width,
            height,
            layer_lands: layers.iter().map(|layer| layer.land).collect(),
            amounts,
            raw: vec![[0.0; MAX_GROUND_LAYERS]; texels],
            images: [empty.clone(), empty.clone()],
            shown: [empty.clone(), empty],
            stale: false,
            colors: Vec::new(),
        };
        let whole = TileRect {
            x0: 0,
            y0: 0,
            x1: map.width(),
            y1: map.height(),
        };
        weights.refresh(lands, whole);
        weights.shown = weights.images.clone();
        weights
    }

    /// Paints the texels of `tiles` again from `lands`, and softens them and those around
    /// them into the weights.
    fn refresh(&mut self, lands: &LandMap, tiles: TileRect) {
        let rect = [tiles.x0, tiles.y0, tiles.x1, tiles.y1].map(|tile| tile * WEIGHT_TEXELS);
        let [x0, y0] = [rect[0].min(self.width), rect[1].min(self.height)];
        let [x1, y1] = [rect[2].min(self.width), rect[3].min(self.height)];
        let mut shares = [0.0f32; MAX_LANDS];
        for y in y0..y1 {
            for x in x0..x1 {
                let texel = y * self.width + x;
                lands.shares(texel_point(x, y), &mut shares);
                let mut weight = [0.0f32; MAX_GROUND_LAYERS];
                for (land, &share) in shares[..lands.count()].iter().enumerate() {
                    if share <= 0.0 {
                        continue;
                    }
                    let mut painted = [0.0f32; MAX_GROUND_LAYERS];
                    for (index, amounts) in self.amounts.iter().enumerate() {
                        let amount = amounts[texel];
                        if amount <= 0.0 || self.layer_lands[index] != land {
                            continue;
                        }
                        for w in &mut painted {
                            *w *= 1.0 - amount;
                        }
                        painted[index] += amount;
                    }
                    for (w, p) in weight.iter_mut().zip(painted) {
                        *w += share * p;
                    }
                }
                self.raw[texel] = weight;
            }
        }
        self.soften([x0, y0, x1, y1]);
    }

    /// The ground's color (linear) around map point `at`: its layers' mean colors as they
    /// lie there now, `bare` where none does.
    fn color_at(&self, at: Vec2, bare: Vec3) -> Vec3 {
        let texel = (at * WEIGHT_TEXELS as f32).max(Vec2::ZERO);
        let x = (texel.x as usize).min(self.width.saturating_sub(1));
        let y = (texel.y as usize).min(self.height.saturating_sub(1));
        let index = (y * self.width + x) * 4;
        let mut sum = Vec3::ZERO;
        let mut whole = 0.0f32;
        for (layer, &color) in self.colors.iter().enumerate() {
            let weight = f32::from(self.shown[layer / 4].pixels[index + layer % 4]) / 255.0;
            sum += color * weight;
            whole += weight;
        }
        // Weights that do not fill the texel leave the rest bare.
        sum / whole.max(1.0) + bare * (1.0 - whole).max(0.0)
    }

    /// Softens the raw weights into the images over `rect` (texels: x0, y0, x1, y1) and as
    /// far around it as the softening reaches, reading the raw weights twice as far out.
    /// Over the whole map this is two box blurs of the whole map.
    fn soften(&mut self, rect: [usize; 4]) {
        /// How far (texels) two box blurs of radius 2 reach.
        const REACH: usize = 4;
        let (width, height) = (self.width, self.height);
        let grow = |by: usize| {
            [
                rect[0].saturating_sub(by),
                rect[1].saturating_sub(by),
                (rect[2] + by).min(width),
                (rect[3] + by).min(height),
            ]
        };
        // Texels within REACH of the part's edges blur short of what lies past them, but
        // are not written (where the part ends at the map's edge, neither does the map).
        let read = grow(2 * REACH);
        let write = grow(REACH);
        let (part_width, part_height) = (read[2] - read[0], read[3] - read[1]);
        let mut part = Vec::with_capacity(part_width * part_height);
        for y in read[1]..read[3] {
            part.extend_from_slice(&self.raw[y * width + read[0]..y * width + read[2]]);
        }
        for _ in 0..2 {
            part = box_blur(&part, part_width, part_height, 2);
        }
        for y in write[1]..write[3] {
            for x in write[0]..write[2] {
                let texel = part[(y - read[1]) * part_width + (x - read[0])];
                let pixel = (y * width + x) * 4;
                for (image, first) in self.images.iter_mut().zip([0, 4]) {
                    for c in 0..4 {
                        image.pixels[pixel + c] =
                            (texel[first + c] * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }

    /// Shows, over `area`, `from` turning into the weights: all of them, or with
    /// `progress` (a map point, and a distance in tiles) only behind a front that far out
    /// from that point, fading over [`SPREAD_BAND`].
    fn show_spread(
        &mut self,
        from: &[RgbaImage; 2],
        area: TileRect,
        progress: Option<(Vec2, f32)>,
    ) {
        let [x0, y0] = [area.x0 * WEIGHT_TEXELS, area.y0 * WEIGHT_TEXELS];
        let x1 = (area.x1 * WEIGHT_TEXELS).min(self.width);
        let y1 = (area.y1 * WEIGHT_TEXELS).min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                let t = progress.map_or(1.0, |(center, front)| {
                    smoothstep(
                        0.0,
                        1.0,
                        (front - center.distance(texel_point(x, y))) / SPREAD_BAND,
                    )
                });
                let pixel = (y * self.width + x) * 4;
                for ((shown, from), to) in self.shown.iter_mut().zip(from).zip(&self.images) {
                    for c in pixel..pixel + 4 {
                        let (a, b) = (f32::from(from.pixels[c]), f32::from(to.pixels[c]));
                        shown.pixels[c] = (a + (b - a) * t).round() as u8;
                    }
                }
            }
        }
        self.stale = true;
    }
}

/// How much a layer lies on each texel before lands are shared out: nothing off its
/// terrains, on them its patches. `terrain` and `tiles` are each texel's terrain and map
/// point.
fn layer_amounts(
    layer: &Surface,
    seed: u32,
    terrain: &[Option<Terrain>],
    tiles: &[Vec2],
) -> Vec<f32> {
    let pattern = on_map(layer.pattern, seed);
    let patches = Patches::new(layer.cover, layer.patch, layer.edge, pattern);
    (terrain.iter().zip(tiles))
        .map(|(terrain, &tile)| match terrain {
            Some(terrain) if layer.terrains.contains(terrain) => patches.at(tile),
            _ => 0.0,
        })
        .collect()
}

/// Smooth noise in 0..1 with features about one unit wide and ragged edges.
pub(super) fn patch_noise(p: Vec2, seed: u32) -> f32 {
    value_noise(p, seed) * 0.6
        + value_noise(p * 2.03 + Vec2::new(5.2, 1.3), seed + 1) * 0.28
        + value_noise(p * 4.1 + Vec2::new(9.7, 3.1), seed + 2) * 0.12
}

/// Smooth noise in 0..1 between random values on the unit grid (`p` not negative).
fn value_noise(p: Vec2, seed: u32) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let s = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (cell.x.max(0.0) as usize, cell.y.max(0.0) as usize);
    let corner = |dx: usize, dy: usize| hash(x + dx, y + dy, seed);
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * s.x;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * s.x;
    top + (bottom - top) * s.y
}

pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A box blur of `radius` texels, across then down.
fn box_blur<const N: usize>(
    source: &[[f32; N]],
    width: usize,
    height: usize,
    radius: usize,
) -> Vec<[f32; N]> {
    let pass = |source: &[[f32; N]], step: (usize, usize)| -> Vec<[f32; N]> {
        let mut out = vec![[0.0; N]; source.len()];
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0.0f32; N];
                let mut count = 0.0;
                for offset in 0..=2 * radius {
                    let (sx, sy) = (
                        (x + offset * step.0).checked_sub(radius * step.0),
                        (y + offset * step.1).checked_sub(radius * step.1),
                    );
                    if let (Some(sx), Some(sy)) = (sx, sy)
                        && sx < width
                        && sy < height
                    {
                        let texel = source[sy * width + sx];
                        for c in 0..N {
                            sum[c] += texel[c];
                        }
                        count += 1.0;
                    }
                }
                out[y * width + x] = sum.map(|c| c / count);
            }
        }
        out
    };
    let across = pass(source, (1, 0));
    pass(&across, (0, 1))
}

/// Darkens `ground`, `texels` pixels a tile, with every shadow.
fn bake_shadows(ground: &mut RgbaImage, texels: f32, shadows: &[Shadow]) {
    let whole = TileRect {
        x0: 0,
        y0: 0,
        x1: ground.width as usize,
        y1: ground.height as usize,
    };
    for shadow in shadows {
        bake_shadow(ground, texels, *shadow, whole);
    }
}

/// Darkens the pixels of `within` (on the image) under `shadow` with its soft disc.
fn bake_shadow(ground: &mut RgbaImage, texels: f32, shadow: Shadow, within: TileRect) {
    if shadow.radius <= 0.0 {
        return;
    }
    let (width, height) = (ground.width as usize, ground.height as usize);
    let (center, reach) = shadow.disc(texels);
    let foot = shadow.at * texels;
    let area = shadow.area(texels, width, height);
    for y in area.y0.max(within.y0)..area.y1.min(within.y1) {
        for x in area.x0.max(within.x0)..area.x1.min(within.x1) {
            let texel = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let d = (texel.distance(center) / reach).min(1.0);
            let falloff = (1.0 - d * d) * (1.0 - d * d);
            let mut keep = 1.0 - 0.42 * falloff;
            if shadow.dug_in {
                let near = 1.0 - smoothstep(FOOT[0], FOOT[1], texel.distance(foot) / reach);
                keep *= 1.0 - FOOT_SHADE * near;
            }
            if keep >= 1.0 {
                continue;
            }
            let index = (y * width + x) * 4;
            for channel in &mut ground.pixels[index..index + 3] {
                *channel = (*channel as f32 * keep) as u8;
            }
        }
    }
}

/// A flat model with one root joint, from vertices in world units.
fn flat_model(
    vertices: Vec<SkinnedVertex>,
    indices: Vec<u32>,
    texture: Option<ModelTexture>,
) -> Result<SkinnedModel, String> {
    let nodes = vec![SkeletonNode {
        name: "root".into(),
        parent: None,
        rest: NodeTransform {
            translation: Vec3::ZERO,
            rotation: glam::Quat::IDENTITY,
            scale: Vec3::ONE,
        },
        ignore_parent_scale: false,
    }];
    let joints = vec![Joint {
        node: 0,
        inverse_bind: Mat4::IDENTITY,
    }];
    let count = indices.len() as u32;
    let model = SkinnedModel::new(vertices, indices, nodes, joints, Vec::new())?;
    match texture {
        Some(texture) => model.with_textures(
            vec![texture],
            vec![MeshPart {
                indices: 0..count,
                texture: Some(0),
            }],
        ),
        None => Ok(model),
    }
}

fn flat_vertex(
    position: Vec3,
    color: [f32; 3],
    uv: [f32; 2],
    texture_weight: f32,
) -> SkinnedVertex {
    SkinnedVertex {
        position: position.to_array(),
        normal: [0.0, 1.0, 0.0],
        color,
        uv,
        texture_weight,
        joints: [0; 4],
        weights: [1.0, 0.0, 0.0, 0.0],
    }
}

/// The ground: a grid over the whole map, one vertex per sample of `relief` at its
/// height (with its normal), textured with `image`. Flat ground is a single square: it
/// looks the same, and every triangle's edge costs its pixels a second time.
fn ground_model(relief: &Relief, map_size: Vec2, image: RgbaImage) -> Result<SkinnedModel, String> {
    let (columns, rows) = if relief.is_flat() {
        (2, 2)
    } else {
        relief.grid()
    };
    let mut vertices = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let uv = [
                column as f32 / (columns - 1).max(1) as f32,
                row as f32 / (rows - 1).max(1) as f32,
            ];
            let (x, z) = (uv[0] * map_size.x, uv[1] * map_size.y);
            let position = Vec3::new(x, relief.sample(column, row), z);
            let mut vertex = flat_vertex(position, [1.0; 3], uv, 1.0);
            vertex.normal = relief.normal(x, z).to_array();
            vertices.push(vertex);
        }
    }
    let (cells_x, cells_z) = (columns - 1, rows - 1);
    let mut indices = Vec::with_capacity(cells_x * cells_z * 6);
    let at = |i: usize, j: usize| (j * columns + i) as u32;
    for j in 0..cells_z {
        for i in 0..cells_x {
            indices.extend([
                at(i, j),
                at(i, j + 1),
                at(i + 1, j),
                at(i + 1, j),
                at(i, j + 1),
                at(i + 1, j + 1),
            ]);
        }
    }
    let texture = ModelTexture {
        key: "map ground".into(),
        image,
    };
    flat_model(vertices, indices, Some(texture))
}

#[cfg(test)]
mod tests {
    use super::super::data;
    use super::*;
    use crate::engine::render::scene_quality::SceneQuality;
    use crate::game::settings::GraphicsSettings;

    const GRASS_AND_SOIL: &str = r#"
[[land.ground]]
color = "grass_color.webp"
normal = "grass_normal.webp"
size = 1.5
terrain = ["plains", "village"]

[[land.ground]]
color = "soil_color.webp"
normal = "soil_normal.webp"
size = 0.8
cover = 0.3
patch = 2.0

[[land.grows]]
places = "trees"
kinds = ["oak"]
chance = 0.5
per_tile = 2
size = [0.8, 1.2]

[[land.grows]]
places = "houses"
terrain = "village"
kinds = ["house"]
chance = 1.0
"#;

    const OAK_AND_HOUSE: &str = r#"
[[prop]]
key = "oak"
model = "models/oak.fbx"
shadow = 0.4

[[prop]]
key = "house"
model = "models/house.fbx"
size = 1.3
always_drawn = true
faces_road = true
"#;

    /// A landscape of lands with these bodies (their ground and what grows on them), the
    /// first "a", the second "b"…, and `props`; borders are 1.2 tiles wide.
    fn landscape(lands: &[&str], props: &str) -> Landscape {
        let lands: String = (lands.iter().zip('a'..))
            .map(|(body, letter)| {
                format!(
                    "[[land]]\nkey = \"{letter}\"\nname = \"{letter}\"\nuk = \"{letter}\"\n\
                     letter = \"{letter}\"\n{body}\n"
                )
            })
            .collect();
        data::landscape(&format!("border = 1.2\n{lands}"), props).unwrap()
    }

    fn sample() -> Landscape {
        landscape(&[GRASS_AND_SOIL], OAK_AND_HOUSE)
    }

    /// `side` x `side` tiles of plains.
    fn plains(side: usize) -> TerrainMap {
        let row = ".".repeat(side);
        TerrainMap::from_rows(&vec![row.as_str(); side])
    }

    /// A `side` x `side` map shared by two lands, the first in its west.
    fn west_and_east(side: usize) -> LandMap {
        let [middle, quarter] = [side as f32 / 2.0, side as f32 / 4.0];
        let points = [
            Vec2::new(quarter, middle),
            Vec2::new(side as f32 - quarter, middle),
        ];
        LandMap::from_points(side, side, &points, 1.2)
    }

    fn sample_map() -> TerrainMap {
        TerrainMap::from_rows(&["....~", "..#=.", "....."])
    }

    /// The weights of `landscape`'s ground over `map`, all of the first land.
    fn ground_weights(map: &TerrainMap, landscape: &Landscape) -> [RgbaImage; 2] {
        let ground = &landscape.ground;
        let lands = LandMap::of_first(map.width(), map.height(), 1, ground.border);
        GroundWeights::new(map, 0, ground, &lands).images
    }

    #[test]
    fn rules_place_props_on_their_terrain_and_stay_put() {
        let landscape = sample();
        let map = sample_map();
        let placements = place(&map, 0, &[(0, 0)], &landscape);
        assert_eq!(placements, place(&map, 0, &[(0, 0)], &landscape));
        // Another seed lays the map out another way.
        assert_ne!(placements, place(&map, 1, &[(0, 0)], &landscape));
        for placement in &placements {
            let tile = (placement.position.x as usize, placement.position.y as usize);
            let expected = if placement.kind == 0 {
                Terrain::Plains
            } else {
                Terrain::Village
            };
            assert_eq!(map.get(tile.0, tile.1), Some(expected), "{placement:?}");
            assert!(tile != (0, 0), "the reserved tile stays clear");
            assert!((0.8..=1.2).contains(&placement.scale.x) || placement.kind == 1);
        }
        // The house always stands, facing the road to its east (+x).
        let house = placements.iter().find(|p| p.kind == 1).unwrap();
        let front = Mat4::from_rotation_y(house.turn).transform_vector3(Vec3::Z);
        assert!(front.abs_diff_eq(Vec3::X, 1e-5), "{front}");
        // Oaks: two per chosen plains tile, about half of the tiles.
        let oaks = placements.iter().filter(|p| p.kind == 0).count();
        assert!(oaks % 2 == 0 && oaks > 4 && oaks < 24, "{oaks}");
    }

    #[test]
    fn zooming_out_thins_the_ordinary_but_keeps_what_is_always_drawn() {
        assert!(thinning_share(FULL_ZOOM) > 1.0 && thinning_share(80.0) > 1.0);
        assert!((thinning_share(THIN_ZOOM_FAR) - THIN_SHARE).abs() < 1e-6);
        assert!((thinning_share(5.0) - THIN_SHARE).abs() < 1e-6);
        let landscape = sample();
        let placements = place(&sample_map(), 0, &[], &landscape);
        for placement in &placements {
            let rank = thinning_rank(placement, &landscape.kinds);
            assert!((0.0..1.0).contains(&rank));
            if placement.kind == 1 {
                assert_eq!(rank, 0.0);
            }
        }
    }

    #[test]
    fn shadows_darken_under_props_only() {
        let landscape = sample();
        let mut ground = RgbaImage::solid(40, 40, [200, 200, 200, 255]);
        let oak = Placement {
            kind: 0,
            position: Vec2::new(5.0, 5.0),
            turn: 0.0,
            scale: Vec2::ONE,
            tint: [1.0; 3],
            snow: 0.0,
            land: None,
        };
        bake_shadows(&mut ground, 4.0, &[oak.shadow(&landscape.kinds)]);
        let pixel = |x: usize, y: usize| ground.pixels[(y * 40 + x) * 4];
        // Four texels per tile: the oak stands at texel (20, 20); the shadow leans away
        // from the sun (+x), and far corners keep their color.
        assert!(pixel(21, 20) < 180, "{}", pixel(21, 20));
        assert!(
            pixel(21, 20) < pixel(19, 20),
            "the shadow leans away from the sun"
        );
        assert_eq!(pixel(0, 0), 200);
        assert_eq!(pixel(39, 39), 200);
        assert!(ground.pixels.chunks(4).all(|p| p[3] == 255));
    }

    /// Around what is dug into it the ground is dark right at its foot, on the sun's side too;
    /// around what stands on it or sways, only where the shadow falls.
    #[test]
    fn the_ground_is_darkest_at_the_foot_of_what_is_dug_in() {
        let light_at = |dug_in: bool, away: f32| {
            let shadow = Shadow {
                at: Vec2::splat(5.0),
                radius: 1.0,
                dug_in,
            };
            let shade = Shade::new(320, 320, Vec2::splat(10.0), &[shadow]);
            let at = ((5.0 + away) * 32.0) as usize;
            f32::from(shade.image.pixels[(160 * 320 + at) * 4]) / 255.0
        };
        // The sun is towards -x.
        assert!(light_at(true, -0.45) < 0.55 && light_at(false, -0.45) > 0.9);
        assert!(light_at(true, 0.45) < 0.45);
        assert!(light_at(true, -0.8) > 0.9 && light_at(true, 1.5) == 1.0);
        // Refreshing any part of it draws the same again.
        let shadow = Shadow {
            at: Vec2::splat(5.0),
            radius: 1.0,
            dug_in: true,
        };
        let mut shade = Shade::new(320, 320, Vec2::splat(10.0), &[shadow]);
        let before = shade.image.clone();
        shade.refresh(shadow.area(32.0, 320, 320), std::iter::once(shadow));
        assert_eq!(shade.image, before);
    }

    #[test]
    fn surfaces_cover_their_share_of_their_terrain_and_spare_the_water() {
        let landscape = sample();
        let map = TerrainMap::from_rows(&[
            "................~~~~",
            "................~~~~",
            "................~~~~",
            "................~~~~",
            "................~~~~",
            "................~~~~",
            "................~~~~",
            "................~~~~",
            "................~~~~",
            "................~~~~",
        ]);
        let [low, high] = ground_weights(&map, &landscape);
        assert_eq!(low.width as usize, map.width() * WEIGHT_TEXELS);
        assert_eq!((high.width, high.height), (low.width, low.height));
        assert!(
            high.pixels.iter().all(|&c| c == 0),
            "two layers fit the first map"
        );
        let texel = |x: usize, y: usize| {
            let at = (y * low.width as usize + x) * 4;
            [low.pixels[at], low.pixels[at + 1]].map(|c| f32::from(c) / 255.0)
        };
        // Away from the water, the layers share every texel; the soil covers about 30%.
        let mut soil = 0.0;
        let mut count = 0.0;
        for y in 0..10 * WEIGHT_TEXELS {
            for x in 0..14 * WEIGHT_TEXELS {
                let [grass, dirt] = texel(x, y);
                assert!((grass + dirt - 1.0).abs() < 0.02, "{grass} + {dirt}");
                soil += dirt;
                count += 1.0;
            }
        }
        assert!((soil / count - 0.3).abs() < 0.08, "{}", soil / count);
        // No layer names water: it keeps its plain color.
        assert_eq!(texel(19 * WEIGHT_TEXELS, 5 * WEIGHT_TEXELS), [0.0, 0.0]);
        // The same map always gets the same ground.
        assert_eq!(ground_weights(&map, &landscape)[0], low);
    }

    #[test]
    fn tints_change_only_color() {
        let mut image = RgbaImage::solid(2, 1, [188, 188, 188, 77]);
        adjust_color(&mut image, 1.0, [0.5, 1.0, 2.0]);
        // sRGB 188 is about half of its linear value at 0.5…
        assert!(
            (136..=138).contains(&image.pixels[0]),
            "{}",
            image.pixels[0]
        );
        assert_eq!(&image.pixels[1..4], &[188, 255, 77]);
        // Without saturation, color turns to a gray of the same brightness.
        let mut image = RgbaImage::solid(1, 1, [200, 40, 40, 255]);
        adjust_color(&mut image, 0.0, [1.0; 3]);
        let [r, g, b, _] = image.pixels[..] else {
            panic!("one pixel")
        };
        assert!(r == g && g == b && (90..=110).contains(&r), "{r} {g} {b}");
    }

    /// Ground of its own for a land.
    const SURFACE: &str = "[[land.ground]]\ncolor = \"c\"\nnormal = \"n\"\nsize = 1.0";

    #[test]
    fn lands_share_out_the_map_with_wandering_blended_borders() {
        let landscape = landscape(&[SURFACE, SURFACE], "");
        let weights = GroundWeights::new(&plains(24), 0, &landscape.ground, &west_and_east(24));
        let [low, _] = weights.images;
        let side = low.width as usize;
        let at = |x: usize, y: usize| {
            let i = (y * side + x) * 4;
            [low.pixels[i], low.pixels[i + 1]].map(|c| f32::from(c) / 255.0)
        };
        // Deep in each land only its own layer lies; everywhere the two add up.
        assert!(at(2 * WEIGHT_TEXELS, 12 * WEIGHT_TEXELS)[0] > 0.98);
        assert!(at(22 * WEIGHT_TEXELS, 12 * WEIGHT_TEXELS)[1] > 0.98);
        let mut crossings = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let [a, b] = at(x, y);
                assert!((a + b - 1.0).abs() < 0.02, "{a} + {b} at {x}, {y}");
            }
            crossings.push((0..side).find(|&x| at(x, y)[1] > 0.5).unwrap_or(side));
        }
        // The border is not a straight line down the middle.
        let (left, right) = (
            crossings.iter().min().unwrap(),
            crossings.iter().max().unwrap(),
        );
        assert!(right - left >= WEIGHT_TEXELS, "{left}..{right}");
        // A blend, not a cut: some texels hold a fair share of both.
        assert!((0..side).any(|x| {
            let [a, b] = at(x, 5 * WEIGHT_TEXELS);
            a > 0.2 && b > 0.2
        }));
    }

    /// What a kind sinks grows with the copy, and is what the flat ground cuts off.
    #[test]
    fn a_kind_sinks_into_the_ground() {
        let props = "[[prop]]\nkey = \"tuft\"\nmodel = \"t.fbx\"\nsize = 3.0\nsink = 0.25\n";
        let landscape = landscape(&[""], props);
        let tuft = PlacedProp {
            kind: 0,
            at: Vec2::new(3.5, 4.5),
            turn: 0.7,
            size: 2.0,
        };
        let placed = dressed(&tuft, &landscape);
        assert_eq!(
            (placed.len(), placed[0].land),
            (1, None),
            "the same on any land"
        );
        let place = placed[0].world_from_model(&landscape.kinds, &Relief::flat(8, 8));
        let cut = place.transform_point3(Vec3::Y * 0.25);
        assert!(cut.distance(Vec3::new(3.5, 0.0, 4.5)) < 1e-5, "{cut}");
        let foot = place.transform_point3(Vec3::ZERO);
        let expected = -0.25 * 2.0 * 3.0 / METERS_PER_TILE;
        assert!((foot.y - expected).abs() < 1e-5, "{foot}");
    }

    /// Neighbouring props sway in phases of their own, always the same for a place.
    #[test]
    fn neighbours_sway_apart() {
        let here = Vec2::new(5.5, 9.5);
        let phases: Vec<f32> = (0..6)
            .map(|step| wind_phase(here + Vec2::new(step as f32 * 0.4, 0.0)))
            .collect();
        assert!(
            phases
                .iter()
                .all(|phase| (0.0..=std::f32::consts::TAU).contains(phase))
        );
        assert!(
            phases
                .windows(2)
                .any(|pair| (pair[0] - pair[1]).abs() > 0.5)
        );
        assert_eq!(wind_phase(here), wind_phase(here));
        assert!(WIND.is_normalized());
    }

    /// Converting tiles repaints the ground around them only, to the new land's
    /// surfaces, spreading out from the middle; the rest of the map keeps its weights.
    #[test]
    fn converted_tiles_take_the_new_lands_ground_and_spread_out() {
        let landscape = landscape(&[SURFACE, SURFACE], "");
        let ground = &landscape.ground;
        let map = plains(24);
        let mut lands = west_and_east(24);
        let mut weights = GroundWeights::new(&map, 0, ground, &lands);
        let before = weights.images.clone();
        let side = before[0].width as usize;
        let second = |image: &RgbaImage, x: usize, y: usize| {
            f32::from(image.pixels[(y * side + x) * 4 + 1]) / 255.0
        };
        let at = |tile: f32| (tile * WEIGHT_TEXELS as f32) as usize;
        assert!(second(&before[0], at(4.5), at(12.5)) < 0.02);

        let changed = lands.convert((4, 12), 2.5, 1).unwrap();
        let area = changed.grown(lands.reach(), map.width(), map.height());
        weights.refresh(&lands, area);
        // The converted middle is the second land's now, wholly.
        assert!(second(&weights.images[0], at(4.5), at(12.5)) > 0.98);
        // Far from it nothing changed, texel for texel.
        for (x, y) in [
            (at(1.5), at(2.5)),
            (at(20.5), at(20.5)),
            (at(4.5), at(22.5)),
        ] {
            assert_eq!(
                second(&weights.images[0], x, y),
                second(&before[0], x, y),
                "{x}, {y}"
            );
        }
        // Refreshing just the area gives what building it all again would.
        let whole = GroundWeights::new(&map, 0, ground, &lands);
        assert_eq!(weights.raw.len(), whole.raw.len());
        let (a, b) = (&weights.images[0].pixels, &whole.images[0].pixels);
        let worst = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(worst <= Some(1), "{worst:?}");

        // While spreading, the middle has turned before the edge of the area.
        let center = Vec2::new(4.5, 12.5);
        weights.show_spread(&before, area, Some((center, 2.0)));
        assert!(weights.stale);
        assert!(second(&weights.shown[0], at(4.5), at(12.5)) > 0.98);
        assert!(second(&weights.shown[0], at(7.5), at(12.5)) < 0.02);
        weights.show_spread(&before, area, None);
        assert_eq!(weights.shown, weights.images);
    }

    /// A map of two lands side by side, meeting at x = 12, whose rule grows a bush with
    /// a contact shadow on every tile of the second.
    const BUSH_AND_STONE: &str = r#"
[[prop]]
key = "bush"
model = "bush.fbx"
looks = ["dead"]
shadow = 0.4

[[prop]]
key = "stone"
model = "stone.fbx"
shadow = 0.4
"#;

    /// Two lands: nothing grows on the first, a bush in the middle of every tile of the
    /// second, as `lines` say.
    /// All of what [`super::place`] places.
    fn place(
        map: &TerrainMap,
        seed: u32,
        clear: &[(usize, usize)],
        landscape: &Landscape,
    ) -> Vec<Placement> {
        super::place(map, seed, clear, landscape, &SceneryDetail::default())
    }

    #[test]
    fn with_less_detail_some_of_the_same_props_stay() {
        let map = plains(30);
        let some = |landscape: &Landscape, vegetation: f32, objects: f32| {
            let detail = SceneryDetail {
                vegetation,
                objects,
                ..SceneryDetail::default()
            };
            super::place(&map, 3, &[], landscape, &detail)
        };
        // Bushes are plants if they sway: then only the plants' share is theirs.
        let still = bushes_in_the_east("per_tile = 4");
        let mut swaying = still.clone();
        swaying.kinds[0].sway = 0.2;
        for (landscape, half, others) in [
            (&still, [1.0, 0.5], [0.1, 1.0]),
            (&swaying, [0.5, 1.0], [1.0, 0.1]),
        ] {
            let all = place(&map, 3, &[], landscape);
            let half = some(landscape, half[0], half[1]);
            let share = half.len() as f32 / all.len() as f32;
            assert!((0.45..0.55).contains(&share), "{share}");
            assert!(half.iter().all(|placement| all.contains(placement)));
            assert_eq!(some(landscape, others[0], others[1]), all);
        }
        // A lawn has no gaps.
        let lawn = bushes_in_the_east("per_tile = 4\neven = true");
        assert_eq!(some(&lawn, 0.2, 0.2), place(&map, 3, &[], &lawn));
    }

    fn bushes_in_the_east(lines: &str) -> Landscape {
        let bushes = format!(
            "[[land.grows]]\nplaces = \"bushes\"\nkinds = [\"bush\"]\nchance = 1.0\n{lines}"
        );
        landscape(&["", &bushes], BUSH_AND_STONE)
    }

    #[test]
    fn a_kind_may_have_a_simpler_model_for_when_the_camera_is_far() {
        let [near, far, dot] = [0, 1, 2].map(ModelId::for_test);
        let mut batch = Batch {
            model: near,
            far: vec![(dot, 30.0), (far, 90.0)],
            props: Vec::new(),
        };
        assert_eq!(batch.model_at(29.0), dot);
        assert_eq!(batch.model_at(30.0), far);
        assert_eq!(batch.model_at(89.0), far);
        assert_eq!(batch.model_at(90.0), near);
        batch.far.clear();
        assert_eq!(batch.model_at(1.0), near);
    }

    /// Plants stand on their own land only, and when tiles change hands they come and go
    /// as the front reaches them, not before.
    #[test]
    fn plants_come_and_go_with_their_land() {
        let landscape = bushes_in_the_east("");
        let map = plains(24);
        let ground = west_and_east(24);
        let mut placements = place(&map, 0, &[], &landscape);
        // And stones placed by hand, which no land grows: the same everywhere.
        placements.extend((0..24).flat_map(|index| {
            let stone = PlacedProp {
                kind: landscape.kind_named("stone").unwrap(),
                at: Vec2::splat(index as f32 + 0.5),
                turn: 0.0,
                size: 1.0,
            };
            dressed(&stone, &landscape)
        }));
        let props: Vec<Prop> = placements
            .iter()
            .map(|placement| {
                let stands = grows_at(Some(&ground), placement.land, placement.position);
                Prop {
                    position: Vec3::new(placement.position.x, 0.0, placement.position.y),
                    instance: PropInstance::new(Mat4::IDENTITY, [1.0; 4]),
                    middle: Vec3::ZERO,
                    extent: 0.0,
                    rank: 0.0,
                    land: placement.land,
                    shadow: placement.shadow(&landscape.kinds),
                    stands,
                    will_stand: stands,
                }
            })
            .collect();
        let shadows = |props: &[Prop]| -> Vec<Shadow> {
            (props.iter().filter(|prop| prop.stands))
                .map(|prop| prop.shadow)
                .collect()
        };
        let shade = Shade::new(192, 192, Vec2::splat(24.0), &shadows(&props));
        let mut scenery = Scenery {
            batches: vec![Batch {
                model: ModelId::for_test(0),
                far: Vec::new(),
                props,
            }],
            lands: Some(Lands {
                map: ground,
                weights: None,
                spread: None,
            }),
            uploaded: Vec::new(),
            ground: None,
            shade: Some(shade),
            map_size: Vec2::splat(24.0),
            relief: Relief::flat(24, 24),
            painted: RgbaImage::solid(1, 1, [0; 4]),
            flakes: 1.0,
            wind_time: 0.0,
            snowstorms: None,
        };
        let standing = |scenery: &Scenery, land: Option<usize>, near: Vec2, radius: f32| {
            let around: Vec<bool> = scenery.batches[0]
                .props
                .iter()
                .filter(|prop| prop.land == land && prop.ground_point().distance(near) <= radius)
                .map(|prop| prop.stands)
                .collect();
            assert!(!around.is_empty());
            around.iter().filter(|stands| **stands).count() as f32 / around.len() as f32
        };
        let (own, other) = (Vec2::new(19.0, 12.0), Vec2::new(4.5, 12.5));
        assert_eq!(standing(&scenery, Some(1), own, 3.0), 1.0);
        assert_eq!(standing(&scenery, Some(1), other, 3.0), 0.0);
        assert_eq!(standing(&scenery, None, Vec2::splat(12.0), 40.0), 1.0);
        // The shade is always that of what stands, wherever the front is.
        let follows = |scenery: &Scenery| {
            let shade = scenery.shade.as_ref().unwrap();
            let anew = Shade::new(
                192,
                192,
                Vec2::splat(24.0),
                &shadows(&scenery.batches[0].props),
            );
            shade.image == anew.image
        };
        assert!(follows(&scenery));
        assert_eq!(scenery.shade.as_ref().unwrap().stale, None);

        assert!(scenery.convert_land((4, 12), 3.5, 1));
        assert_eq!(standing(&scenery, Some(1), other, 3.0), 0.0);
        // The front is a tile out: the middle has turned, what lies past it has not.
        scenery.update(1.0 / SPREAD_SPEED);
        assert_eq!(standing(&scenery, Some(1), other, 0.7), 1.0);
        assert!(standing(&scenery, Some(1), other, 3.0) < 0.5);
        assert!(follows(&scenery));
        assert!(scenery.shade.as_ref().unwrap().stale.is_some());
        scenery.update(10.0);
        assert!(follows(&scenery));
        assert!(!scenery.is_changing());
        assert_eq!(standing(&scenery, Some(1), other, 2.0), 1.0);
        // And away again, with the land.
        assert!(scenery.convert_land((4, 12), 3.5, 0));
        scenery.update(10.0);
        assert_eq!(standing(&scenery, Some(1), other, 3.0), 0.0);
        assert_eq!(standing(&scenery, None, Vec2::splat(12.0), 40.0), 1.0);
        assert!(follows(&scenery));
    }

    #[test]
    fn a_rule_colors_what_it_places() {
        let landscape = bushes_in_the_east("tint = [0.5, 0.5]\ncolor = [1.0, 0.5, 2.0]");
        let placed = place(&plains(4), 0, &[], &landscape);
        assert_eq!(placed.len(), 16);
        assert!(placed.iter().all(|bush| bush.tint == [0.5, 0.25, 1.0]));
        assert!(placed.iter().all(|bush| bush.land == Some(1)));
    }

    /// A prop placed by hand is dressed as the land under it grows it, and keeps a look the
    /// map names.
    #[test]
    fn a_prop_placed_by_hand_follows_the_land_under_it() {
        let grows = |kind: &str, lines: &str| {
            format!(
                "[[land.grows]]\nplaces = \"p\"\nkinds = [\"stone\", \"{kind}\"]\nchance = 1.0\n{lines}"
            )
        };
        let (green, dead) = (
            grows("bush", "color = [0.5, 1.0, 0.5]"),
            grows(
                "dead_bush",
                "tint = [0.5, 1.0]\nsnow = 1.0\nsnow_depth = [0.2, 0.6]",
            ),
        );
        let landscape = landscape(&[&green, &dead, ""], BUSH_AND_STONE);
        let [bush, dead_bush] = ["bush", "dead_bush"].map(|key| landscape.kind_named(key).unwrap());
        let by_hand = |kind: usize| PlacedProp {
            kind,
            at: Vec2::new(3.5, 4.5),
            turn: 0.3,
            size: 1.5,
        };
        let stands = dressed(&by_hand(bush), &landscape);
        let looks: Vec<(usize, Option<usize>, [f32; 3])> = (stands.iter())
            .map(|placed| (placed.kind, placed.land, placed.tint))
            .collect();
        assert_eq!(
            looks,
            [
                (bush, Some(0), [0.5, 1.0, 0.5]),
                (dead_bush, Some(1), [0.75; 3]),
                (bush, Some(2), [1.0; 3]),
            ]
        );
        assert_eq!([stands[0].snow, stands[2].snow], [0.0; 2]);
        assert!((stands[1].snow - 0.4).abs() < 1e-6);
        for placed in &stands {
            assert_eq!(placed.position, Vec2::new(3.5, 4.5));
            assert_eq!((placed.turn, placed.scale), (0.3, Vec2::splat(1.5)));
        }
        let kept = dressed(&by_hand(dead_bush), &landscape);
        assert_eq!(
            (kept.len(), kept[0].kind, kept[0].land),
            (1, dead_bush, None)
        );
    }

    /// At every point, seams included, exactly one land's things stand.
    #[test]
    fn one_land_and_no_more_grows_at_a_point() {
        let points = [[4.0, 4.0], [12.0, 4.0], [8.0, 12.0]].map(Vec2::from);
        let lands = LandMap::from_points(16, 16, &points, 1.2);
        for index in 0..160 * 160 {
            let at = Vec2::new((index % 160) as f32, (index / 160) as f32) / 10.0;
            let growing = (0..3).filter(|&land| grows_at(Some(&lands), Some(land), at));
            assert_eq!(growing.count(), 1, "{at}");
        }
        assert!(grows_at(Some(&lands), None, Vec2::splat(8.0)));
    }

    /// Snow lies on the share of a rule's props it names, as deep as it says.
    #[test]
    fn snow_lies_on_some_of_a_rules_props() {
        let of = |lines: &str| place(&plains(40), 0, &[], &bushes_in_the_east(lines));
        assert!(of("").iter().all(|placement| placement.snow == 0.0));
        let here = of("snow = 0.4\nsnow_depth = [0.3, 0.6]");
        let snowy: Vec<f32> = (here.iter().map(|placement| placement.snow))
            .filter(|snow| *snow > 0.0)
            .collect();
        let share = snowy.len() as f32 / here.len() as f32;
        assert!((0.33..0.47).contains(&share), "{share} of {}", here.len());
        assert!(snowy.iter().all(|snow| (0.3..=0.6).contains(snow)));
    }

    /// A lawn: every tile has its square number of tufts, each in its own cell.
    #[test]
    fn an_even_rule_covers_its_tiles_like_a_lawn() {
        let landscape = bushes_in_the_east("per_tile = 10\neven = true\nspread = 0.5");
        let map = TerrainMap::from_rows(&["....", "....", "...."]);
        let placements = place(&map, 0, &[], &landscape);
        assert_eq!(placements.len(), 4 * 3 * 9);
        let cells: std::collections::HashSet<(i32, i32)> = placements
            .iter()
            .map(|placement| (placement.position * 3.0).floor().as_ivec2().into())
            .collect();
        assert_eq!(cells.len(), placements.len());
    }

    #[test]
    fn rules_in_patches_cover_their_share() {
        let landscape = bushes_in_the_east("cover = 0.3\npatch = 4.0\nedge = 0.0");
        let placements = place(&plains(32), 0, &[], &landscape);
        let share = placements.len() as f32 / (32.0 * 32.0);
        assert!((share - 0.3).abs() < 0.05, "{share}");
        // Patches, not a sprinkle: most props have a neighbour on a next tile.
        let tiles: std::collections::HashSet<(i32, i32)> = placements
            .iter()
            .map(|p| (p.position.x as i32, p.position.y as i32))
            .collect();
        let crowded = tiles
            .iter()
            .filter(|&&(x, y)| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|(dx, dy)| tiles.contains(&(x + dx, y + dy)))
            })
            .count();
        assert!(
            crowded as f32 > tiles.len() as f32 * 0.8,
            "{crowded} of {}",
            tiles.len()
        );
    }

    /// What a tile looks like depends on the tile alone: neither more lands and props in the
    /// data nor another shape of the map around it moves anything.
    #[test]
    fn nothing_far_away_moves_what_grows_on_a_tile() {
        let bushes = "[[land.grows]]\nplaces = \"bushes\"\nkinds = [\"bush\"]\nchance = 0.7\n\
                      per_tile = 3\nspread = 0.4\ncover = 0.4\n";
        let stones = "[[land.grows]]\nplaces = \"stones\"\nkinds = [\"stone\"]\nchance = 1.0\n";
        let alone = landscape(&[bushes], BUSH_AND_STONE);
        let among = landscape(&[&format!("{stones}{bushes}"), stones], BUSH_AND_STONE);
        let bushes_of = |side: usize, landscape: &Landscape| -> Vec<Placement> {
            (place(&plains(side), 5, &[], landscape).into_iter())
                .filter(|placed| placed.kind == 0 && placed.position.max_element() < 11.0)
                .collect()
        };
        let here = bushes_of(12, &alone);
        assert!(!here.is_empty());
        assert_eq!(here, bushes_of(12, &among));
        assert_eq!(here, bushes_of(40, &alone));
    }

    /// A tile that changes hands keeps its plants' places: what withers stood there green.
    #[test]
    fn lands_share_the_places_of_their_plants() {
        let grows = |kind: &str, places: &str, cover: f32| {
            format!(
                "[[land.grows]]\nkinds = [\"{kind}\"]\nplaces = \"{places}\"\nchance = 0.6\n\
                 per_tile = 3\nspread = 0.4\ncover = {cover}\n"
            )
        };
        let green = grows("bush", "tufts", 0.4);
        let dead = grows("bush", "others", 0.4) + &grows("dead_bush", "tufts", 0.2);
        let landscape = landscape(&[&green, &dead], BUSH_AND_STONE);
        let placements = place(&plains(24), 0, &[], &landscape);
        let stand = |kind: usize, land: usize| -> Vec<(Vec2, f32, Vec2)> {
            (placements.iter())
                .filter(|placed| placed.kind == kind && placed.land == Some(land))
                .map(|placed| (placed.position, placed.turn, placed.scale))
                .collect()
        };
        let (green, own, dead) = (stand(0, 0), stand(0, 1), stand(1, 1));
        assert!(!dead.is_empty() && dead.len() < green.len(), "a part of it");
        assert!(dead.iter().all(|plant| green.contains(plant)));
        assert!(
            !own.iter().any(|plant| green.contains(plant)),
            "places of its own"
        );
    }

    /// A model too large for the GPU's buffers is refused, not a crash, and the next one
    /// still goes up. Needs a GPU, so it runs only when asked for:
    /// `cargo test too_large_for_the_gpu -- --ignored`.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_model_too_large_for_the_gpu_is_refused() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let limits = wgpu::Limits {
            max_buffer_size: 1 << 20,
            ..wgpu::Limits::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: limits,
            ..Default::default()
        }))
        .unwrap();
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut scene = SceneRenderer::new(&device, &queue, format, SceneQuality::default());
        let model = |count: u32| {
            let vertex = |i: u32| flat_vertex(Vec3::splat(i as f32), [1.0; 3], [0.0; 2], 0.0);
            flat_model((0..count).map(vertex).collect(), (0..count).collect(), None).unwrap()
        };
        let large = model(16_002);
        let problems = [
            scene.create_model(&device, &queue, &large).unwrap_err(),
            scene
                .create_static_model(&device, &queue, &large)
                .unwrap_err(),
            scene
                .create_plant_model(&device, &queue, &large)
                .unwrap_err(),
        ];
        for problem in problems {
            assert!(
                problem.starts_with("too large: 5334 triangles"),
                "{problem}"
            );
        }
        assert!(scene.create_model(&device, &queue, &model(300)).is_ok());
    }

    /// Draws the plain map's ground to pictures, for judging its look and its cost
    /// without the game's window; needs a GPU, so it runs only when asked for:
    /// `GROUND_SHOTS="start,24,24,42" cargo test --release ground_to_pictures -- --ignored
    /// --nocapture`. Each shot is `name,x,y,zoom[,yaw degrees[,seconds]]` (the wind's
    /// clock), split by `;`; the pictures go to `GROUND_OUT` (the temporary folder
    /// without it), `GROUND_WIDTH` pixels wide (1920 without it) with the graphics options
    /// `GROUND_GRAPHICS` (see [`GraphicsSettings::from_env`]). With `GROUND_MOVES` set it also times the view zooming in and out
    /// by a few notches of the wheel, turning and panning from there, and draws frames of
    /// each as it moves (`<name>_<movement><frame>`). `GROUND_MAP` is another map's file to draw.
    #[test]
    #[ignore = "draws pictures on the GPU"]
    fn ground_to_pictures() {
        // What is missing from the pictures is told in the log.
        let _ = tracing_subscriber::fmt()
            .with_env_filter("warn,wgpu_hal=off")
            .try_init();
        let number = |name: &str, or: u32| {
            std::env::var(name).map_or(or, |value| value.parse::<u32>().unwrap())
        };
        let width = number("GROUND_WIDTH", 1920);
        let size = [width, width * 9 / 16];
        let graphics = GraphicsSettings::from_env("GROUND_GRAPHICS");
        let quality = graphics.scene_quality(true);
        let instance = wgpu::Instance::default();
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        };
        let adapter = pollster::block_on(instance.request_adapter(&options)).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        let mut scene = SceneRenderer::new(
            &device,
            &queue,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            quality,
        );
        scene.set_scale(graphics.resolution_scale.share());
        scene.ensure_target(&device, size);
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        // As the files are now, not as they were when this was built.
        let read = |file: &str| std::fs::read_to_string(assets.join(file)).unwrap();
        let landscape = data::landscape(&read("data/lands.toml"), &read("data/props.toml"));
        let landscape = landscape.unwrap_or_else(|problem| panic!("{problem}"));
        let file = std::env::var_os("GROUND_MAP").map_or_else(
            || assets.join("maps/plain/map.toml"),
            std::path::PathBuf::from,
        );
        let map = WorldMap::load(&file, &landscape).unwrap_or_else(|problem| panic!("{problem}"));
        let mut scenery = Scenery::new(
            &map,
            &landscape,
            &graphics.scenery_detail(),
            &assets,
            &device,
            &queue,
            &mut scene,
        );
        let out = std::env::var_os("GROUND_OUT")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from);
        let shots = std::env::var("GROUND_SHOTS").unwrap_or_else(|_| "start,24,24,42".into());
        for shot in shots.split(';') {
            let mut parts = shot.split(',');
            let name = parts.next().unwrap();
            let numbers: Vec<f32> = parts.map(|part| part.trim().parse().unwrap()).collect();
            let at = |index: usize, or: f32| numbers.get(index).copied().unwrap_or(or);
            let map_size = Vec2::new(map.terrain.width() as f32, map.terrain.height() as f32);
            let viewport = Vec2::new(size[0] as f32, size[1] as f32);
            let mut camera = IsoCamera::new(map_size, viewport, at(2, 42.0), 5.0, 768.0);
            camera.set_yaw(camera.yaw() + at(3, 0.0).to_radians());
            // The eighth number: how steeply it looks down, degrees.
            camera.set_pitch(at(7, camera.pitch().to_degrees()).to_radians());
            camera.look_at(Vec2::new(at(0, 24.0), at(1, 24.0)));
            camera.set_grid(scene.grid(size));
            scenery.wind_time = at(4, 10.0);
            // The sixth number: the age of a snowstorm in the middle of the picture; and
            // its radius.
            if let Some(storms) = &mut scenery.snowstorms {
                let center = Vec2::new(at(0, 24.0), at(1, 24.0));
                let storm =
                    crate::game::world::snowstorms::Storm::blowing(center, at(6, 5.5), at(5, 0.0));
                storms.set_storm((at(5, 0.0) > 0.0).then_some(storm));
            }
            let mut frame = SceneFrame::default();
            scenery.draw(&camera, &mut frame);
            let target = scene.target_view().clone();
            let render = |scene: &mut SceneRenderer, frame: &SceneFrame| {
                let started = std::time::Instant::now();
                let mut encoder = device.create_command_encoder(&Default::default());
                let target = crate::engine::render::FrameTarget {
                    device: &device,
                    queue: &queue,
                    view: &target,
                    width: size[0],
                    height: size[1],
                };
                scene.render(&target, &mut encoder, frame);
                queue.submit([encoder.finish()]);
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                started.elapsed().as_secs_f32() * 1000.0
            };
            // Drawn whole (as changed lands are): sharpened, then once more from the cache.
            let mut whole = f32::INFINITY;
            for _ in 0..3 {
                scene.clear_ground_cache();
                whole = whole.min(render(&mut scene, &frame));
            }
            let cached = (0..5)
                .map(|_| render(&mut scene, &frame))
                .fold(f32::INFINITY, f32::min);
            println!("{name}: whole {whole:.1} ms, from the cache {cached:.1} ms");
            let save = |scene: &SceneRenderer, name: &str| {
                let image = scene.read_target(&device, &queue);
                image::RgbaImage::from_raw(image.width, image.height, image.pixels)
                    .unwrap()
                    .save(out.join(format!("{name}.png")))
                    .unwrap();
            };
            save(&scene, name);
            if std::env::var_os("GROUND_MOVES").is_none() {
                continue;
            }
            // The view moving as a player moves it, frame by frame: the average cost.
            for movement in ["in", "out", "turn", "pan"] {
                // At rest long enough for the ground around the view to be ready.
                for _ in 0..8 {
                    render(&mut scene, &frame);
                }
                let (mut camera, mut total, mut worst) = (camera, 0.0, 0.0_f32);
                let mut heading = camera;
                const FRAMES: usize = 40;
                for index in 0..FRAMES {
                    let before = camera;
                    // Four notches or strokes, each eased towards as the map's screen does.
                    let stroke = index % 4 == 0 && index < 16;
                    match movement {
                        "in" if stroke => heading.zoom_at(viewport * 0.5, heading.zoom() * 1.18),
                        "out" if stroke => heading.zoom_at(viewport * 0.5, heading.zoom() / 1.18),
                        "turn" if stroke => heading.set_yaw(heading.yaw() + 0.2),
                        "pan" => camera.pan_screen(Vec2::new(14.0, 8.0)),
                        _ => {}
                    }
                    if movement != "pan" {
                        let ease = 1.0 - (-14.0_f32 / 60.0).exp();
                        let zoom = camera.zoom() * (heading.zoom() / camera.zoom()).powf(ease);
                        camera.zoom_at(viewport * 0.5, zoom);
                        camera.set_yaw(camera.yaw() + (heading.yaw() - camera.yaw()) * ease);
                    }
                    let mut frame = SceneFrame::default();
                    scenery.draw(&camera, &mut frame);
                    frame.heading = (movement != "pan").then(|| Scenery::seen_by(&heading));
                    frame.view.ground_since = camera.ground_since(&before);
                    let took = render(&mut scene, &frame);
                    (total, worst) = (total + took, worst.max(took));
                    if matches!(index, 4 | 10 | 16) {
                        save(&scene, &format!("{name}_{movement}{index}"));
                    }
                }
                // At rest again, until its own sharp picture is whole.
                let mut frame = SceneFrame::default();
                scenery.draw(&camera, &mut frame);
                let rest: Vec<f32> = (0..20).map(|_| render(&mut scene, &frame)).collect();
                println!(
                    "  {movement}: {:.1} ms a frame, {worst:.1} ms at most, then {:.1} ms at most",
                    total / FRAMES as f32,
                    rest.iter().copied().fold(0.0, f32::max)
                );
            }
        }
    }

    #[test]
    fn the_ground_and_the_tile_frame_are_flat_models() {
        let ground = ground_model(
            &Relief::flat(48, 48),
            Vec2::new(48.0, 48.0),
            RgbaImage::solid(4, 4, [9; 4]),
        )
        .unwrap();
        let bounds = ground.bounds();
        assert!(bounds.min.abs_diff_eq(Vec3::ZERO, 1e-5));
        assert!(bounds.max.abs_diff_eq(Vec3::new(48.0, 0.0, 48.0), 1e-4));
        assert_eq!(ground.textures().len(), 1);
        assert_eq!(ground.vertices().len(), 4, "flat: a single square");
    }
}
