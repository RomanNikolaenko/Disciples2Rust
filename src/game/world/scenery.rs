//! The map's scenery: props (trees, rocks, buildings…) standing on its tiles, the ground
//! they stand on, and the frame around the tile under the pointer.
//!
//! What stands where is data, in the map's `scenery.toml` (see [`SceneryConfig`]):
//! - **kinds**: a model each, with its size, contact shadow, and whether it is drawn as
//!   a baked sprite (trees: thousands of them would otherwise cost millions of triangles
//!   a frame), always drawn however far the camera zooms out (buildings), or turned to
//!   face a road beside it. A kind may instead come as sprites baked beforehand
//!   ([`BakedSprites`], made by the game's `--bake-sprites` tool): models too heavy to
//!   ship or to load are drawn exactly as if baked when the map loads. Such a kind can
//!   have a look for each land (`by_land`): every prop shows the look of the land it
//!   stands in, so the lands' trees differ as their ground does, on the same spots, and
//!   change with it when the land is converted;
//! - **rules**: on which terrain a kind stands, how often, how many per tile, how big,
//!   and whether in patches (a share of the terrain in noise-shaped patches: forests
//!   with clearings); a hash of each tile's position decides the rest, so a map always
//!   looks the same;
//! - **ground**: optional photographed surfaces (grass, soil, sand…) for the ground, each
//!   on its terrains in patches of a given share and size, lit by the sun, and the lands
//!   sharing out the map (see [`LandMap`]), each with surfaces of its own. Converting
//!   tiles to another land ([`Scenery::convert_land`]) repaints the ground around them
//!   and changes the props' looks there, the change spreading out from its middle;
//! - **heights**: optional relief, hills raised from a landscape height map (see
//!   [`Relief`]); the ground, the props and the figures stand on it;
//! - **figures**: animated figures (see `super::figure`) standing on given tiles.
//!
//! A map without the file, or with empty lists, shows just its painted ground.
//!
//! Scale: model meters become tiles at [`METERS_PER_TILE`], and every kind has a size of
//! its own on top (maps show buildings and crags larger than life).
//!
//! The ground is a flat grid over the map: its photographed surfaces where the map has
//! them, otherwise its painted terrain shown unlit (its light is painted in), either way
//! with soft contact shadows baked under the props, away from the sun. All of it is drawn
//! instanced by the 3D layer; copies off screen are skipped each frame, and as
//! the camera zooms out the ordinary props thin out (always the same ones, so nothing
//! flickers).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use glam::{Mat4, Vec2, Vec3, Vec4Swizzles as _};
use serde::Deserialize;

use super::lands::{LandMap, MAX_LANDS, TileRect};
use super::map::{Terrain, TerrainMap};
use super::relief::{Hill, Relief};
use crate::engine::assets::{self, RgbaImage};
use crate::engine::model::fbx::{self, LoadOptions, TextureCache};
use crate::engine::model::{
    Joint, MeshPart, ModelTexture, NodeTransform, SkeletonNode, SkinnedModel, SkinnedVertex,
};
use crate::engine::render::scene_renderer::{
    AtlasCell, GroundDetail, GroundLayer, GroundRing, GroundSquare, MAX_GROUND_LAYERS, ModelId,
    PropInstance, SceneFrame, SceneLight, SceneRenderer, SceneView,
};
use crate::engine::scene::iso_camera::{IsoCamera, PITCH, START_YAW};

/// Model meters per map tile.
pub(crate) const METERS_PER_TILE: f32 = 6.0;
/// World units over which the map fades to black at its edges.
const EDGE_FADE: f32 = 3.0;
/// Most props one rule stands on a tile.
const MAX_PER_TILE: usize = 8;
/// Props stand at least this far (tiles) inside the map: nearer, where the map fades to
/// black, they would loom over the dark around it.
const PROP_EDGE_MARGIN: f32 = 1.0;
/// Texels per tile of the ground surfaces' weight maps.
const WEIGHT_TEXELS: usize = 8;
/// How fast (tiles per second) a change of land spreads out from its middle, and how
/// wide (tiles) the front over which the old ground turns into the new one is.
const SPREAD_SPEED: f32 = 6.0;
const SPREAD_BAND: f32 = 1.5;
/// Ambient light of the map: low, for a darker, more dramatic look.
const AMBIENT: f32 = 0.3;
/// Turns each sprite kind is baked at (copies take the nearest), the sprite atlas's
/// side in texels and cells per row, its texture key, and how far sprites stand out
/// towards the camera (world units) so the ground does not clip their base.
const SPRITE_TURNS: usize = 6;
const ATLAS_SIZE: u32 = 2048;
const ATLAS_COLUMNS: u32 = 10;
const SPRITE_ATLAS_KEY: &str = "scenery sprites";
const SPRITE_LIFT: f32 = 0.3;
/// Zoom (screen pixels per world unit) from which every prop is drawn, and the share
/// still drawn at [`THIN_ZOOM_FAR`] and below.
const FULL_ZOOM: f32 = 38.0;
const THIN_ZOOM_FAR: f32 = 22.0;
const THIN_SHARE: f32 = 0.4;
/// The hovered tile's frame: width (tiles), height above the ground, color (linear).
const OUTLINE_WIDTH: f32 = 0.05;
const OUTLINE_LIFT: f32 = 0.03;
const OUTLINE_COLOR: [f32; 3] = [0.85, 0.6, 0.25];
const SCENERY_VERSION: u32 = 1;
/// The wind (for kinds that sway; its gusts and puffs drift across the map in
/// shaders/props.wgsl): the unit world (x, z) direction it blows towards (+x: from the
/// screen's upper left, where the sun is, as the camera starts, to its lower right); and
/// after how many seconds its clock starts over (a single jump in the motion, kept rare;
/// the shader's sines would lose precision on a clock left running for days).
const WIND: Vec2 = Vec2::new(1.0, 0.0);
const WIND_CYCLE: f32 = 3600.0;

/// Towards the sun, world space: from the screen's upper left, about 45° up.
pub fn sun() -> Vec3 {
    Vec3::new(-0.7, 0.71, -0.1).normalize()
}

/// The map's `scenery.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneryFile {
    version: u32,
    #[serde(default)]
    ground: Option<GroundFile>,
    #[serde(default)]
    heights: Option<HeightsFile>,
    #[serde(default)]
    kinds: Vec<KindFile>,
    #[serde(default)]
    rules: Vec<RuleFile>,
    #[serde(default)]
    props: Vec<PropFile>,
    #[serde(default)]
    figures: Vec<FigureFile>,
    #[serde(default)]
    capital: Option<CapitalFile>,
    #[serde(default)]
    sites: Vec<SiteFile>,
    #[serde(default)]
    cities: Vec<CityFile>,
    #[serde(default)]
    treasures: Vec<TreasureFile>,
    #[serde(default)]
    bags: Vec<BagFile>,
}

/// A city: its tile, its level and the garrison that guards it at the start.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CityFile {
    at: [usize; 2],
    #[serde(default = "first_level")]
    level: u32,
    #[serde(default)]
    garrison: Vec<UnitFile>,
}

fn first_level() -> u32 {
    1
}

/// A gold mine or a mana source: its kind's name and its tile.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SiteFile {
    kind: String,
    at: [usize; 2],
}

/// A treasure: its tile and the gold and mana it holds (mana by its kind's key: `dawn`,
/// `ash`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TreasureFile {
    at: [usize; 2],
    #[serde(default)]
    gold: u32,
    #[serde(default)]
    mana: BTreeMap<String, u32>,
}

/// A bag of goods: its tile and the items in it, by name (see `super::items`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BagFile {
    at: [usize; 2],
    items: Vec<String>,
}

/// The player's capital: its tile and the garrison it starts with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CapitalFile {
    at: [usize; 2],
    #[serde(default)]
    garrison: Vec<UnitFile>,
}

/// One prop the map places by hand, besides the rules' ones.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PropFile {
    /// Its kind's name.
    kind: String,
    /// Map point of its base (tiles; a tile's middle is its corner + 0.5).
    at: [f32; 2],
    /// Turn about the vertical, degrees.
    #[serde(default)]
    turn: f32,
    /// Scale on top of the kind's size.
    #[serde(default = "one")]
    size: f32,
}

/// A figure standing on the map.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FigureFile {
    /// Its kind's name (`super::figure::kind_named`).
    kind: String,
    /// Its tile.
    at: [usize; 2],
    /// The player commands it (others are enemies).
    #[serde(default)]
    player: bool,
    /// Where it stands in its squad, e.g. "front middle" (see `super::squad::Cell`);
    /// the front line's middle when not given.
    #[serde(default)]
    cell: Option<String>,
    /// The units it leads.
    #[serde(default)]
    squad: Vec<UnitFile>,
    /// The items it has, by name (see `super::items`): worn where it has a place for
    /// them, carried otherwise.
    #[serde(default)]
    items: Vec<String>,
}

/// A unit in a figure's squad.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitFile {
    kind: String,
    cell: String,
}

/// A figure the map places: its kind's name, its tile, whether the player commands it,
/// and its squad (names as the map gives them; the world screen reads them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigurePlacement {
    pub kind: String,
    pub tile: (usize, usize),
    pub player: bool,
    /// Where it stands in its squad; `None`: the front line's middle.
    pub cell: Option<String>,
    pub squad: Vec<UnitPlacement>,
    /// Its items' names.
    pub items: Vec<String>,
}

/// A gold mine or a mana source the map places: its kind's name (see
/// [`super::economy::SiteKind::key`]) and its tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitePlacement {
    pub kind: String,
    pub tile: (usize, usize),
}

/// A treasure or a bag of goods the map places: its tile and what it holds (names as
/// the map gives them; the world screen reads them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreasurePlacement {
    pub tile: (usize, usize),
    pub hoard: HoardPlacement,
}

/// What a treasure or a bag of goods holds, as the map names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoardPlacement {
    /// A treasure: gold, and mana by its kind's key.
    Riches {
        gold: u32,
        mana: BTreeMap<String, u32>,
    },
    /// A bag of goods: its items' names.
    Goods(Vec<String>),
}

/// A city the map places, nobody's: its tile, its level and the units of its garrison
/// at the start (names as the map gives them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityPlacement {
    pub tile: (usize, usize),
    pub level: u32,
    pub garrison: Vec<UnitPlacement>,
}

/// The player's capital the map places: its tile and the units of its garrison at the
/// start (names as the map gives them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapitalPlacement {
    pub tile: (usize, usize),
    pub garrison: Vec<UnitPlacement>,
}

/// A unit in a figure's squad: its kind's name and its place's (e.g. "back top").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitPlacement {
    pub kind: String,
    pub cell: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroundFile {
    /// Multiplies the lit surfaces' colors (photographed albedo is dark).
    #[serde(default = "one")]
    brightness: f32,
    /// Scales the slopes of the surfaces' normal maps.
    #[serde(default = "one")]
    relief: f32,
    /// Points (tiles) the map is shared out among: each place belongs to the nearest
    /// one's land, the borders wandering a little. Layers naming a land lie in it only.
    #[serde(default)]
    lands: Vec<[f32; 2]>,
    /// About how wide the blend between two neighbouring lands is, tiles.
    #[serde(default = "default_border")]
    border: f32,
    /// Painted in order, each over the ones before.
    #[serde(default)]
    layers: Vec<GroundLayerFile>,
}

/// The map's relief (see [`Relief`]).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeightsFile {
    /// The hills' landscape height map, unless they name their own: relative to the
    /// assets directory, a WebP of 16-bit heights (`examples/import_ground_textures.rs
    /// height` makes one; see `engine::assets::load_height`).
    #[serde(default)]
    map: Option<String>,
    /// 0..1: the share of the height map's range that stays plain.
    #[serde(default = "default_floor")]
    floor: f32,
    #[serde(default)]
    hills: Vec<HillFile>,
}

/// One copy of the height map.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HillFile {
    /// Map point (tiles) of its middle.
    at: [f32; 2],
    /// Tiles across.
    #[serde(default = "default_hill_size")]
    size: f32,
    /// Height of its highest point, tiles.
    #[serde(default = "default_peak")]
    peak: f32,
    /// Turn, degrees.
    #[serde(default)]
    turn: f32,
    /// Its own height map (as `[heights] map`).
    #[serde(default)]
    map: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroundLayerFile {
    /// Color and normal textures, relative to the assets directory (as
    /// `examples/import_ground_textures.rs` makes them).
    color: String,
    normal: String,
    /// Tiles one repeat of the textures covers.
    size: f32,
    /// Terrain names the surface lies on.
    terrain: Vec<String>,
    /// 0..1: the share of those terrains' area it covers (1: all of it).
    #[serde(default = "one")]
    cover: f32,
    /// About how wide its patches are, tiles.
    #[serde(default = "default_patch")]
    patch: f32,
    /// 0..1: how gradually its patches fade out at their edges.
    #[serde(default = "default_edge")]
    edge: f32,
    /// Layers naming the same field share one patch pattern (give them the same
    /// `patch`): the smaller share then lies inside the larger, as bare soil inside a
    /// stretch of trampled grass. Without one a layer's patches are its own.
    #[serde(default)]
    field: Option<String>,
    /// The land it lies in (1: the first of `lands`); without one, in every land.
    #[serde(default)]
    land: Option<usize>,
    /// How colorful (0: gray, 1: as photographed), applied before `tint`.
    #[serde(default = "one")]
    saturation: f32,
    /// Multiplies the color (linear), to match surfaces photographed apart.
    #[serde(default = "white")]
    tint: [f32; 3],
    /// Light given off by its lowest places, its cracks (linear color, may exceed 1):
    /// lava. Unlit by the sun.
    #[serde(default)]
    glow: [f32; 3],
    /// 0..1: up to which height the cracks glow (more: wider veins).
    #[serde(default = "default_glow_depth")]
    glow_depth: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KindFile {
    name: String,
    /// FBX, relative to the assets directory; or else
    #[serde(default)]
    model: Option<String>,
    /// sprites baked beforehand: their description (see [`BakedSprites`]), relative to
    /// the assets directory.
    #[serde(default)]
    baked: Option<String>,
    /// Baked sprites for each land, in the order of `[ground] lands` (with `baked`
    /// only): a prop shows the look of the land it stands in; lands past the list, and
    /// maps without lands, show `baked`.
    #[serde(default)]
    by_land: Vec<String>,
    #[serde(default = "one")]
    size: f32,
    /// Contact shadow radius at size 1, tiles.
    #[serde(default)]
    shadow: f32,
    #[serde(default)]
    sprite: bool,
    #[serde(default)]
    always_drawn: bool,
    #[serde(default)]
    faces_road: bool,
    /// How far the wind bends it: the share of its height its top moves at full gust
    /// (0: still). 3D models only.
    #[serde(default)]
    sway: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    /// A terrain name: "plains", "forest", "hills", "mountains", …
    terrain: String,
    /// Kind names, one picked per prop.
    kinds: Vec<String>,
    /// 0..1: the share of the terrain's tiles that get props.
    chance: f32,
    #[serde(default = "one_count")]
    per_tile: usize,
    /// How far from the tile's middle a prop may stand (tiles).
    #[serde(default = "default_spread")]
    spread: f32,
    /// Scale range on top of the kind's size.
    #[serde(default = "one_range")]
    size: [f32; 2],
    /// Height range relative to the width (crags taller than wide).
    #[serde(default = "one_range")]
    stretch: [f32; 2],
    /// Brightness range.
    #[serde(default = "one_range")]
    tint: [f32; 2],
    /// 0..1: the share of the terrain's area it covers, in patches (1: everywhere):
    /// within them `chance` holds, outside nothing stands.
    #[serde(default = "one")]
    cover: f32,
    /// About how wide its patches are, tiles.
    #[serde(default = "default_patch")]
    patch: f32,
    /// 0..1: how gradually its patches thin out at their edges.
    #[serde(default = "default_edge")]
    edge: f32,
}

fn default_patch() -> f32 {
    4.0
}
fn default_edge() -> f32 {
    0.3
}
fn default_border() -> f32 {
    1.5
}
fn default_glow_depth() -> f32 {
    0.35
}
fn default_floor() -> f32 {
    0.15
}
fn default_hill_size() -> f32 {
    16.0
}
fn default_peak() -> f32 {
    3.0
}
fn white() -> [f32; 3] {
    [1.0; 3]
}
fn one() -> f32 {
    1.0
}
fn one_count() -> usize {
    1
}
fn default_spread() -> f32 {
    0.25
}
fn one_range() -> [f32; 2] {
    [1.0, 1.0]
}

/// Where a kind's looks come from.
#[derive(Debug, Clone, PartialEq)]
enum KindSource {
    /// An FBX model (relative to the assets directory).
    Model(String),
    /// Sprites baked beforehand: their description (see [`BakedSprites`]).
    Baked(String),
}

/// A kind of prop: its model and how it stands and is drawn.
#[derive(Debug, Clone, PartialEq)]
struct PropKind {
    source: KindSource,
    /// Baked sprites per land (see [`KindFile::by_land`]).
    looks: Vec<String>,
    size: f32,
    shadow: f32,
    sprite: bool,
    always_drawn: bool,
    faces_road: bool,
    /// See [`KindFile::sway`].
    sway: f32,
}

/// A placement rule (see [`RuleFile`]), with names resolved.
#[derive(Debug, Clone, PartialEq)]
struct Rule {
    terrain: Terrain,
    kinds: Vec<usize>,
    chance: f32,
    per_tile: usize,
    spread: f32,
    size: [f32; 2],
    stretch: [f32; 2],
    tint: [f32; 2],
    cover: f32,
    patch: f32,
    edge: f32,
}

/// One ground surface (see [`GroundLayerFile`]), with names resolved.
#[derive(Debug, Clone, PartialEq)]
struct GroundLayerConfig {
    color: String,
    normal: String,
    size: f32,
    terrains: Vec<Terrain>,
    cover: f32,
    patch: f32,
    edge: f32,
    /// Seed of its patch pattern: shared by the layers of one field.
    pattern: u32,
    /// Index into [`GroundConfig::lands`].
    land: Option<usize>,
    saturation: f32,
    tint: [f32; 3],
    glow: [f32; 3],
    glow_depth: f32,
}

/// The ground's surfaces (see [`GroundFile`]); at least one.
#[derive(Debug, Clone, PartialEq)]
struct GroundConfig {
    brightness: f32,
    relief: f32,
    lands: Vec<Vec2>,
    border: f32,
    layers: Vec<GroundLayerConfig>,
}

/// The map's relief, resolved (see [`HeightsFile`]); at least one hill.
#[derive(Debug, Clone, PartialEq)]
struct HeightsConfig {
    /// Every height map the hills use, once each; [`Hill::map`] indexes it.
    maps: Vec<String>,
    floor: f32,
    hills: Vec<Hill>,
}

/// A map's scenery description; empty when the map has none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneryConfig {
    kinds: Vec<PropKind>,
    rules: Vec<Rule>,
    /// Props placed by hand (see [`PropFile`]).
    props: Vec<Placement>,
    ground: Option<GroundConfig>,
    heights: Option<HeightsConfig>,
    figures: Vec<FigurePlacement>,
    capital: Option<CapitalPlacement>,
    sites: Vec<SitePlacement>,
    cities: Vec<CityPlacement>,
    /// Its treasures, then its bags of goods.
    treasures: Vec<TreasurePlacement>,
}

impl SceneryConfig {
    /// The figures the map places, in the file's order.
    pub fn figures(&self) -> &[FigurePlacement] {
        &self.figures
    }

    /// The player's capital, if the map has one.
    pub fn capital(&self) -> Option<&CapitalPlacement> {
        self.capital.as_ref()
    }

    /// The gold mines and mana sources the map places, in the file's order.
    pub fn sites(&self) -> &[SitePlacement] {
        &self.sites
    }

    /// The cities the map places, in the file's order.
    pub fn cities(&self) -> &[CityPlacement] {
        &self.cities
    }

    /// The treasures the map places, then its bags of goods, each in the file's order.
    pub fn treasures(&self) -> &[TreasurePlacement] {
        &self.treasures
    }

    /// The map points the props placed by hand stand on (figures walk round them).
    pub fn placed_props(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.props.iter().map(|placement| placement.position)
    }

    /// Reads `path`; a missing file is an empty scenery, a broken one is reported and
    /// empty too (the map still works).
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).unwrap_or_else(|problem| {
                tracing::error!(path = %path.display(), "scenery ignored: {problem}");
                Self::default()
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                tracing::error!(path = %path.display(), "scenery unreadable: {error}");
                Self::default()
            }
        }
    }

    fn parse(text: &str) -> Result<Self, String> {
        let file: SceneryFile = toml::from_str(text).map_err(|error| error.to_string())?;
        if file.version != SCENERY_VERSION {
            return Err(format!("unsupported version {}", file.version));
        }
        let kinds: Vec<PropKind> = file
            .kinds
            .iter()
            .map(|kind| {
                let source = match (&kind.model, &kind.baked) {
                    (Some(model), None) => KindSource::Model(model.clone()),
                    (None, Some(baked)) => KindSource::Baked(baked.clone()),
                    _ => {
                        return Err(format!(
                            "kind {:?} needs a model or baked sprites, not both",
                            kind.name
                        ));
                    }
                };
                if !kind.by_land.is_empty() && !matches!(source, KindSource::Baked(_)) {
                    return Err(format!(
                        "kind {:?}: looks by land need baked sprites",
                        kind.name
                    ));
                }
                // Baked sprites are sprites.
                let sprite = kind.sprite || matches!(source, KindSource::Baked(_));
                if kind.sway > 0.0 && sprite {
                    return Err(format!(
                        "kind {:?}: only 3D models sway in the wind, not sprites",
                        kind.name
                    ));
                }
                Ok(PropKind {
                    sprite,
                    source,
                    looks: kind.by_land.clone(),
                    size: kind.size.max(0.0),
                    shadow: kind.shadow.max(0.0),
                    always_drawn: kind.always_drawn,
                    faces_road: kind.faces_road,
                    sway: if kind.sway.is_finite() {
                        kind.sway.clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                })
            })
            .collect::<Result<Vec<PropKind>, String>>()?;
        let kind_named = |name: &str| {
            file.kinds
                .iter()
                .position(|kind| kind.name == name)
                .ok_or_else(|| format!("unknown kind {name:?}"))
        };
        let rules = file
            .rules
            .iter()
            .map(|rule| {
                let terrain = terrain_named(&rule.terrain)?;
                let kind_indices = rule
                    .kinds
                    .iter()
                    .map(|name| kind_named(name))
                    .collect::<Result<Vec<usize>, String>>()?;
                if kind_indices.is_empty() {
                    return Err(format!("a rule for {:?} names no kinds", rule.terrain));
                }
                Ok(Rule {
                    terrain,
                    kinds: kind_indices,
                    chance: rule.chance.clamp(0.0, 1.0),
                    per_tile: rule.per_tile.clamp(1, MAX_PER_TILE),
                    spread: rule.spread.clamp(0.0, 0.5),
                    size: rule.size,
                    stretch: rule.stretch,
                    tint: rule.tint,
                    cover: rule.cover.clamp(0.0, 1.0),
                    patch: rule.patch.max(0.25),
                    edge: rule.edge.clamp(0.0, 1.0),
                })
            })
            .collect::<Result<Vec<Rule>, String>>()?;
        let props = file
            .props
            .iter()
            .map(|prop| {
                let kind = kind_named(&prop.kind)?;
                let at = Vec2::from(prop.at);
                if !at.is_finite() || !prop.turn.is_finite() || !prop.size.is_finite() {
                    return Err(format!(
                        "a {:?} prop: `at`, `turn` and `size` must be finite numbers",
                        prop.kind
                    ));
                }
                Ok(Placement {
                    kind,
                    position: at,
                    turn: prop.turn.to_radians(),
                    scale: Vec2::splat(prop.size.max(0.0)),
                    tint: [1.0; 3],
                })
            })
            .collect::<Result<Vec<Placement>, String>>()?;
        let ground = match file.ground {
            Some(ground) if !ground.layers.is_empty() => {
                if ground.layers.len() > MAX_GROUND_LAYERS {
                    return Err(format!(
                        "{} ground layers, at most {MAX_GROUND_LAYERS}",
                        ground.layers.len()
                    ));
                }
                let land_count = ground.lands.len();
                if land_count > MAX_LANDS {
                    return Err(format!("{land_count} lands, at most {MAX_LANDS}"));
                }
                let layers = ground
                    .layers
                    .into_iter()
                    .enumerate()
                    .map(|(index, layer)| {
                        let land = match layer.land {
                            Some(land) if (1..=land_count).contains(&land) => Some(land - 1),
                            Some(land) => {
                                return Err(format!(
                                    "ground layer {} names land {land} of {land_count}",
                                    index + 1
                                ));
                            }
                            None => None,
                        };
                        Ok(GroundLayerConfig {
                            pattern: match &layer.field {
                                Some(field) => pattern_seed(field),
                                None => 300 + index as u32 * 7,
                            },
                            land,
                            saturation: layer.saturation.max(0.0),
                            tint: layer.tint.map(|c| c.max(0.0)),
                            glow: layer.glow.map(|c| c.max(0.0)),
                            glow_depth: layer.glow_depth.clamp(0.01, 1.0),
                            terrains: layer
                                .terrain
                                .iter()
                                .map(|name| terrain_named(name))
                                .collect::<Result<Vec<Terrain>, String>>()?,
                            color: layer.color,
                            normal: layer.normal,
                            size: layer.size.max(0.01),
                            cover: layer.cover.clamp(0.0, 1.0),
                            patch: layer.patch.max(0.25),
                            edge: layer.edge.clamp(0.0, 1.0),
                        })
                    })
                    .collect::<Result<Vec<GroundLayerConfig>, String>>()?;
                Some(GroundConfig {
                    brightness: ground.brightness.max(0.0),
                    relief: ground.relief.max(0.0),
                    lands: ground.lands.iter().map(|&at| Vec2::from(at)).collect(),
                    border: ground.border.max(0.05),
                    layers,
                })
            }
            _ => None,
        };
        let heights = match file.heights {
            Some(heights) if !heights.hills.is_empty() => {
                let mut maps: Vec<String> = Vec::new();
                let mut hills = Vec::new();
                for (index, hill) in heights.hills.iter().enumerate() {
                    let path = hill.map.as_ref().or(heights.map.as_ref()).ok_or_else(|| {
                        format!("hill {} has no height map (nor has [heights])", index + 1)
                    })?;
                    let map = match maps.iter().position(|known| known == path) {
                        Some(map) => map,
                        None => {
                            maps.push(path.clone());
                            maps.len() - 1
                        }
                    };
                    hills.push(Hill {
                        at: Vec2::from(hill.at),
                        size: hill.size.max(0.5),
                        peak: hill.peak.max(0.0),
                        turn: hill.turn.to_radians(),
                        map,
                    });
                }
                Some(HeightsConfig {
                    maps,
                    floor: heights.floor.clamp(0.0, 0.99),
                    hills,
                })
            }
            _ => None,
        };
        let units = |units: &[UnitFile]| {
            units
                .iter()
                .map(|unit| UnitPlacement {
                    kind: unit.kind.clone(),
                    cell: unit.cell.clone(),
                })
                .collect()
        };
        let figures = file
            .figures
            .iter()
            .map(|figure| FigurePlacement {
                kind: figure.kind.clone(),
                tile: (figure.at[0], figure.at[1]),
                player: figure.player,
                cell: figure.cell.clone(),
                squad: units(&figure.squad),
                items: figure.items.clone(),
            })
            .collect();
        let capital = file.capital.as_ref().map(|capital| CapitalPlacement {
            tile: (capital.at[0], capital.at[1]),
            garrison: units(&capital.garrison),
        });
        let sites = file
            .sites
            .iter()
            .map(|site| SitePlacement {
                kind: site.kind.clone(),
                tile: (site.at[0], site.at[1]),
            })
            .collect();
        let cities = file
            .cities
            .iter()
            .map(|city| CityPlacement {
                tile: (city.at[0], city.at[1]),
                level: city.level,
                garrison: units(&city.garrison),
            })
            .collect();
        let riches = file.treasures.iter().map(|treasure| TreasurePlacement {
            tile: (treasure.at[0], treasure.at[1]),
            hoard: HoardPlacement::Riches {
                gold: treasure.gold,
                mana: treasure.mana.clone(),
            },
        });
        let goods = file.bags.iter().map(|bag| TreasurePlacement {
            tile: (bag.at[0], bag.at[1]),
            hoard: HoardPlacement::Goods(bag.items.clone()),
        });
        let treasures = riches.chain(goods).collect();
        Ok(Self {
            kinds,
            rules,
            props,
            ground,
            heights,
            figures,
            capital,
            sites,
            cities,
            treasures,
        })
    }
}

/// The relief `config` describes over `map`; flat without one, or when its height map
/// cannot be read (reported).
fn build_relief(config: Option<&HeightsConfig>, map: &TerrainMap, assets_dir: &Path) -> Relief {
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

/// A patch pattern's seed for a field's name (FNV-1a).
fn pattern_seed(field: &str) -> u32 {
    field.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// The terrain called `name` (any case).
fn terrain_named(name: &str) -> Result<Terrain, String> {
    Terrain::ALL
        .into_iter()
        .find(|terrain| terrain.name().eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("unknown terrain {name:?}"))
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
}

impl Placement {
    /// Its base on the ground of `relief`.
    fn base(&self, relief: &Relief) -> Vec3 {
        let (x, z) = (self.position.x, self.position.y);
        Vec3::new(x, relief.height(x, z), z)
    }

    fn world_from_model(&self, kinds: &[PropKind], relief: &Relief) -> Mat4 {
        let size = kinds[self.kind].size / METERS_PER_TILE;
        Mat4::from_translation(self.base(relief))
            * Mat4::from_rotation_y(self.turn)
            * Mat4::from_scale(Vec3::new(self.scale.x, self.scale.y, self.scale.x) * size)
    }

    /// The instance tint: its color, and how unlit (0 lit, 1 as baked).
    fn tint4(&self, unlit: f32) -> [f32; 4] {
        [self.tint[0], self.tint[1], self.tint[2], unlit]
    }

    /// Contact shadow radius, tiles.
    fn shadow(&self, kinds: &[PropKind]) -> f32 {
        kinds[self.kind].shadow * kinds[self.kind].size * self.scale.x
    }
}

/// A copy ready to draw: where it stands (for culling) and its instance.
#[derive(Debug, Clone, Copy)]
struct Prop {
    position: Vec3,
    instance: PropInstance,
    /// 0 for props always drawn; otherwise drawn while the zoom's share is above it.
    rank: f32,
}

/// Copies of one drawable: a 3D model, or one baked view of one (a sprite).
struct Batch {
    model: ModelId,
    props: Vec<Prop>,
}

/// A copy of a sprite kind: drawn with the quad of its look (see [`PropKind::looks`])
/// at the turn it shows the camera (see [`group_sprites`]).
#[derive(Debug, Clone, Copy)]
struct SpriteProp {
    kind: usize,
    /// Its own turn about +Y (radians), as a 3D copy would stand.
    turn: f32,
    /// Map point of its base: the land there decides its look.
    position: Vec2,
    /// 0: the kind's own; then one per land.
    look: usize,
    /// Its base on the ground (world).
    base: Vec3,
    /// Its quad's size (world units): across, and up.
    size: Vec2,
    tint: [f32; 4],
    /// See [`Prop::rank`].
    rank: f32,
}

impl SpriteProp {
    /// The baked turn (0..[`SPRITE_TURNS`]) that shows it as a camera at `yaw` sees it:
    /// the sprites were baked from [`START_YAW`], and turning the camera by some angle
    /// shows a copy as if it had turned the other way.
    fn shown_turn(&self, yaw: f32) -> usize {
        nearest_turn(self.turn - (yaw - START_YAW))
    }

    /// Its quad, standing towards a camera at `yaw` (and a little out towards it, so the
    /// ground does not clip its base).
    fn instance(&self, yaw: f32) -> PropInstance {
        let back_to_world = IsoCamera::rotation_at(yaw).transpose();
        let lifted = self.base + IsoCamera::eye_direction_at(yaw) * SPRITE_LIFT;
        let world_from_sprite = Mat4::from_translation(lifted)
            * back_to_world
            * Mat4::from_scale(Vec3::new(self.size.x, self.size.y, self.size.x));
        PropInstance::new(world_from_sprite, self.tint)
    }
}

/// The look a prop of a kind with `land_looks` looks per land shows in `land`: that
/// land's, or the kind's own (0) for lands past them and maps without lands.
fn look_for(land_looks: usize, land: Option<usize>) -> usize {
    land.filter(|&land| land < land_looks)
        .map_or(0, |land| land + 1)
}

/// `props` as a camera at `yaw` sees them, in batches by kind, look and the turn they
/// show it, each drawn with its quad in `looks` (per kind: per look, one quad per turn).
fn group_sprites(
    props: &[SpriteProp],
    looks: &[Option<Vec<Vec<ModelId>>>],
    yaw: f32,
) -> Vec<Batch> {
    let mut groups: std::collections::BTreeMap<(usize, usize, usize), Vec<Prop>> =
        std::collections::BTreeMap::new();
    for prop in props {
        groups
            .entry((prop.kind, prop.look, prop.shown_turn(yaw)))
            .or_default()
            .push(Prop {
                position: prop.base,
                instance: prop.instance(yaw),
                rank: prop.rank,
            });
    }
    groups
        .into_iter()
        .filter_map(|((kind, look, turn), props)| {
            let model = *looks.get(kind)?.as_ref()?.get(look)?.get(turn)?;
            Some(Batch { model, props })
        })
        .collect()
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
/// to the new weights behind a front moving out at [`SPREAD_SPEED`], and each prop takes
/// its new look as the front passes it.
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
    /// Sprite props still to change: index, new look, and distance from `center`.
    pending: Vec<(usize, usize, f32)>,
}

/// How one kind's sprites were framed in the atlas (model units, in the view frame):
/// the cell's half side, and the height of its center above the model's base; and how
/// much taller than that the quad is drawn (1: as baked).
#[derive(Debug, Clone, Copy, PartialEq)]
struct SpriteFrame {
    half: f32,
    center_y: f32,
    stretch: f32,
}

pub struct Scenery {
    /// The 3D models drawn instanced, each with its copies.
    batches: Vec<Batch>,
    /// The sprite kinds' copies, and their batches (see [`group_sprites`]) as a camera
    /// at `sprite_yaw` sees them, regrouped when looks change or the camera turns.
    sprite_props: Vec<SpriteProp>,
    sprite_batches: Vec<Batch>,
    sprite_yaw: f32,
    /// Each sprite kind's looks (per look, one quad per turn); `None` for other kinds.
    looks: Vec<Option<Vec<Vec<ModelId>>>>,
    /// Each kind's looks per land (see [`PropKind::looks`]).
    land_looks: Vec<usize>,
    /// `None` for maps without ground.
    lands: Option<Lands>,
    /// Every model uploaded, to free on leaving.
    uploaded: Vec<ModelId>,
    ground: Option<ModelId>,
    /// Whether the ground has its surfaces (then it draws the hovered tile's frame
    /// itself, following the relief).
    detailed: bool,
    outline: Option<ModelId>,
    map_size: Vec2,
    relief: Relief,
    /// Seconds the wind has blown, starting over every [`WIND_CYCLE`].
    wind_time: f32,
}

impl Scenery {
    /// Places `config`'s props on `map` (keeping `reserved` tiles clear for figures),
    /// loads and uploads their models, bakes the sprite kinds, and lays the ground under
    /// them: `config`'s surfaces, over `ground` (the painted terrain covering the whole
    /// map) where they leave it bare.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        map: &TerrainMap,
        config: &SceneryConfig,
        reserved: &[(usize, usize)],
        mut ground: RgbaImage,
        assets_dir: &Path,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut SceneRenderer,
    ) -> Self {
        let started = std::time::Instant::now();
        let kinds = &config.kinds;
        let map_size = Vec2::new(map.width() as f32, map.height() as f32);
        let mut placements = place(map, reserved, &config.rules, kinds);
        placements.extend_from_slice(&config.props);
        placements.retain(|placement| {
            let inside = placement.position.min(map_size - placement.position);
            inside.min_element() >= PROP_EDGE_MARGIN
        });
        placements.sort_by_key(|placement| placement.kind);
        let relief = build_relief(config.heights.as_ref(), map, assets_dir);
        bake_shadows(&mut ground, map_size, &placements, kinds);
        // The lands, and the ground's surfaces following them.
        let land_map = config.ground.as_ref().map(|ground_config| {
            LandMap::from_points(
                map.width(),
                map.height(),
                &ground_config.lands,
                ground_config.border,
            )
        });
        let mut weights = None;
        if let (Some(ground_config), Some(land_map)) = (&config.ground, &land_map) {
            // The surfaces' shade: the same contact shadows, alone.
            let mut shade = RgbaImage::solid(ground.width, ground.height, [255; 4]);
            bake_shadows(&mut shade, map_size, &placements, kinds);
            let built = GroundWeights::new(map, ground_config, land_map);
            if set_ground_surfaces(
                ground_config,
                &built.images,
                &shade,
                assets_dir,
                device,
                queue,
                scene,
            ) {
                weights = Some(built);
            }
        }
        let detailed = weights.is_some();

        // Models that share textures decode each once.
        let cache = TextureCache::default();
        let options = LoadOptions {
            cache: Some(&cache),
            ..LoadOptions::default()
        };
        let loaded: Vec<Option<(SkinnedModel, ModelId)>> = kinds
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                if !placements.iter().any(|placement| placement.kind == index) {
                    return None;
                }
                let KindSource::Model(path) = &kind.source else {
                    return None;
                };
                match fbx::load_with(&assets_dir.join(path), options) {
                    Ok(model) => {
                        let id = scene.create_static_model(device, queue, &model);
                        Some((model, id))
                    }
                    Err(error) => {
                        tracing::error!("scenery model missing: {error}");
                        None
                    }
                }
            })
            .collect();
        let mut uploaded: Vec<ModelId> = loaded.iter().flatten().map(|(_, id)| *id).collect();

        // Sprites: bake each sprite kind seen from the camera at a few turns.
        let rotation = IsoCamera::rotation_at(START_YAW);
        let sprite_kinds: Vec<(usize, SpriteFrame)> = loaded
            .iter()
            .enumerate()
            .filter(|(kind, _)| kinds[*kind].sprite)
            .filter_map(|(kind, model)| {
                let (model, _) = model.as_ref()?;
                Some((kind, sprite_frame(model, rotation)))
            })
            .collect();
        let cells: Vec<AtlasCell> = sprite_kinds
            .iter()
            .flat_map(|&(kind, frame)| {
                let model = loaded[kind].as_ref().map(|(_, id)| *id);
                (0..SPRITE_TURNS).filter_map(move |turn| {
                    Some(AtlasCell {
                        model: model?,
                        cell_from_model: cell_from_model(frame, rotation, turn),
                    })
                })
            })
            .collect();
        // Each sprite kind's looks (the first its own, then one per land with
        // `by_land`), each look's quads one per turn.
        let mut sprites: Vec<Option<Vec<Vec<ModelId>>>> = vec![None; kinds.len()];
        if !cells.is_empty() {
            match scene.bake_atlas(
                device,
                queue,
                ATLAS_SIZE,
                ATLAS_COLUMNS,
                &sprite_light(rotation),
                &cells,
            ) {
                Ok(atlas) => {
                    let layout = AtlasLayout {
                        size: ATLAS_SIZE,
                        columns: ATLAS_COLUMNS,
                        turns: SPRITE_TURNS as u32,
                    };
                    let mut atlas = Some(atlas);
                    for (slot, &(kind, frame)) in sprite_kinds.iter().enumerate() {
                        let first = (slot * SPRITE_TURNS) as u32;
                        sprites[kind] = Some(vec![sprite_quads(
                            frame,
                            layout,
                            first,
                            atlas.take(),
                            SPRITE_ATLAS_KEY,
                            device,
                            queue,
                            scene,
                            &mut uploaded,
                        )]);
                    }
                }
                Err(problem) => {
                    tracing::error!(
                        "sprite kinds stay 3D, their sprites cannot be baked: {problem}"
                    );
                }
            }
        }
        // Once baked, the sprite kinds' own models are no longer drawn.
        for &(kind, _) in &sprite_kinds {
            if sprites[kind].is_some()
                && let Some((_, id)) = &loaded[kind]
            {
                scene.release_model(*id);
                uploaded.retain(|model| model != id);
            }
        }
        // Sprites baked beforehand, each file once however many kinds or lands use it.
        let mut baked_looks: HashMap<String, Option<Vec<ModelId>>> = HashMap::new();
        for (index, kind) in kinds.iter().enumerate() {
            let KindSource::Baked(own) = &kind.source else {
                continue;
            };
            if !placements.iter().any(|placement| placement.kind == index) {
                continue;
            }
            let mut look = |path: &String| -> Option<Vec<ModelId>> {
                if let Some(known) = baked_looks.get(path) {
                    return known.clone();
                }
                let loaded = match BakedSprites::load(&assets_dir.join(path)) {
                    Ok((baked, atlas)) => Some(sprite_quads(
                        baked.frame(),
                        baked.layout(),
                        0,
                        Some(atlas),
                        path,
                        device,
                        queue,
                        scene,
                        &mut uploaded,
                    )),
                    Err(problem) => {
                        tracing::error!("baked sprites missing: {problem}");
                        None
                    }
                };
                baked_looks.insert(path.clone(), loaded.clone());
                loaded
            };
            let Some(own_quads) = look(own) else {
                continue;
            };
            // A land whose look is missing shows the kind's own.
            let mut looks = vec![own_quads.clone()];
            for path in &kind.looks {
                looks.push(look(path).unwrap_or_else(|| own_quads.clone()));
            }
            sprites[index] = Some(looks);
        }
        // The land a prop stands in, for its look.
        let land_of = |position: Vec2| land_map.as_ref().map(|lands| lands.land_at(position));
        let land_looks: Vec<usize> = kinds.iter().map(|kind| kind.looks.len()).collect();

        // Batches of the 3D models; the sprites' copies, batched by look and turn below.
        let mut batches: Vec<Batch> = Vec::new();
        let mut sprite_props: Vec<SpriteProp> = Vec::new();
        for kind in 0..kinds.len() {
            let of_kind = placements.iter().filter(|placement| placement.kind == kind);
            match &sprites[kind] {
                None => {
                    let Some((model, id)) = &loaded[kind] else {
                        continue;
                    };
                    // Swaying kinds bend about their base, the model standing on its
                    // origin; their top's height (model units) scales the bend.
                    let top = model.bounds().max.y;
                    let size = kinds[kind].size / METERS_PER_TILE;
                    batches.push(Batch {
                        model: *id,
                        props: of_kind
                            .map(|placement| {
                                let reach = kinds[kind].sway * top * size * placement.scale.y;
                                Prop {
                                    position: placement.base(&relief),
                                    instance: PropInstance::new(
                                        placement.world_from_model(kinds, &relief),
                                        placement.tint4(0.0),
                                    )
                                    .swaying(
                                        reach,
                                        wind_phase(placement.position),
                                        top,
                                    ),
                                    rank: thinning_rank(placement, kinds),
                                }
                            })
                            .collect(),
                    });
                }
                Some(_) => {
                    for placement in of_kind {
                        let size = kinds[kind].size / METERS_PER_TILE * placement.scale.x;
                        // The rule's stretch draws the quad taller (in its own up).
                        let tall = placement.scale.y / placement.scale.x.max(1e-3);
                        sprite_props.push(SpriteProp {
                            kind,
                            turn: placement.turn,
                            position: placement.position,
                            look: look_for(land_looks[kind], land_of(placement.position)),
                            base: placement.base(&relief),
                            size: Vec2::new(size, size * tall),
                            tint: placement.tint4(1.0),
                            rank: thinning_rank(placement, kinds),
                        });
                    }
                }
            }
        }
        let sprite_batches = group_sprites(&sprite_props, &sprites, START_YAW);

        let ground = match ground_model(&relief, map_size, ground) {
            Ok(model) => Some(scene.create_static_model(device, queue, &model)),
            Err(problem) => {
                tracing::error!("the ground cannot be built: {problem}");
                None
            }
        };
        let outline = match outline_model() {
            Ok(model) => Some(scene.create_static_model(device, queue, &model)),
            Err(problem) => {
                tracing::error!("the tile frame cannot be built: {problem}");
                None
            }
        };
        tracing::info!(
            props = placements.len(),
            sprite_cells = cells.len(),
            ms = started.elapsed().as_millis(),
            "scenery placed"
        );
        Self {
            batches,
            sprite_props,
            sprite_batches,
            sprite_yaw: START_YAW,
            looks: sprites,
            land_looks,
            lands: land_map.map(|map| Lands {
                map,
                weights,
                spread: None,
            }),
            uploaded,
            ground,
            detailed,
            outline,
            map_size,
            relief,
            wind_time: 0.0,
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
    /// [`LandMap::convert`]): the ground around them and the props' looks there change
    /// too, spreading out from `tile` over the next frames ([`Self::update`]). A change
    /// still spreading goes on from what the ground shows. False if nothing changed.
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
        let pending = self
            .sprite_props
            .iter()
            .enumerate()
            .filter(|(_, prop)| area.contains(prop.position))
            .filter_map(|(index, prop)| {
                let look = look_for(
                    self.land_looks[prop.kind],
                    Some(lands.map.land_at(prop.position)),
                );
                (look != prop.look).then(|| (index, look, center.distance(prop.position)))
            })
            .collect();
        lands.spread = Some(Spread {
            center,
            area,
            reach,
            elapsed: 0.0,
            from,
            pending,
        });
        true
    }

    /// Turns the sprites towards a camera at `yaw`: their quads face it, each showing
    /// the baked turn it sees (call before [`Self::draw`] with the same camera). Nothing
    /// to do while the camera keeps its turn.
    pub fn face_camera(&mut self, yaw: f32) {
        if yaw == self.sprite_yaw {
            return;
        }
        self.sprite_yaw = yaw;
        if !self.sprite_props.is_empty() {
            self.sprite_batches = group_sprites(&self.sprite_props, &self.looks, yaw);
        }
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
        let Some(spread) = &mut lands.spread else {
            return;
        };
        spread.elapsed += dt.max(0.0);
        let front = spread.elapsed * SPREAD_SPEED;
        let done = front >= spread.reach + SPREAD_BAND;
        // Each prop takes its new look as the middle of the front passes it.
        let waiting = spread.pending.len();
        let props = &mut self.sprite_props;
        spread.pending.retain(|&(index, look, distance)| {
            let passed = done || distance <= front - SPREAD_BAND * 0.5;
            if passed {
                props[index].look = look;
            }
            !passed
        });
        if spread.pending.len() != waiting {
            self.sprite_batches = group_sprites(&self.sprite_props, &self.looks, self.sprite_yaw);
        }
        if let (Some(weights), Some(from)) = (&mut lands.weights, &spread.from) {
            let progress = (!done).then_some((spread.center, front));
            weights.show_spread(from, spread.area, progress);
        }
        if done {
            lands.spread = None;
        }
    }

    /// Uploads what the ground shows if it changed since the last upload.
    pub fn upload(&mut self, queue: &wgpu::Queue, scene: &mut SceneRenderer) {
        let Some(weights) = self
            .lands
            .as_mut()
            .and_then(|lands| lands.weights.as_mut())
            .filter(|weights| weights.stale)
        else {
            return;
        };
        weights.stale = false;
        let [low, high] = &weights.shown;
        if let Err(problem) = scene.update_ground_weights(queue, [low, high]) {
            tracing::error!("the ground cannot follow the lands: {problem}");
        }
    }

    /// Sets the frame's view and light for `camera` and queues the ground, the frame
    /// around `hovered`, `ring` (the ground with surfaces paints it) and the props on
    /// screen.
    pub fn draw(
        &self,
        camera: &IsoCamera,
        hovered: Option<(usize, usize)>,
        ring: Option<GroundRing>,
        frame: &mut SceneFrame,
    ) {
        let clip_from_world = camera.clip_from_world();
        let light_from_world = camera.view_rotation();
        // The ground with surfaces draws the hovered tile's frame over itself, flat at
        // the height of the tile's middle, as the outline model below lies.
        let square = hovered
            .filter(|_| self.detailed)
            .map(|(x, y)| GroundSquare {
                corner: Vec2::new(x as f32, y as f32),
                height: self.relief.height(x as f32 + 0.5, y as f32 + 0.5),
                side: 1.0,
                width: OUTLINE_WIDTH,
                color: OUTLINE_COLOR,
            });
        let eye = camera.eye_direction();
        frame.view = SceneView {
            clip_from_world,
            light_from_world,
            map_size: self.map_size,
            edge_fade: EDGE_FADE,
            sight_slant: Vec2::new(eye.x, eye.z) / eye.y,
            ground_square: square,
            ground_ring: ring.filter(|_| self.detailed),
            wind: WIND,
            wind_time: self.wind_time,
            // The screen that keeps the fog of war turns it on.
            fog: false,
        };
        frame.light.direction = light_from_world.transform_vector3(sun());
        frame.light.ambient = AMBIENT;

        let unlit = [1.0, 1.0, 1.0, 1.0];
        if let Some(ground) = self.ground {
            frame.push_ground(ground, PropInstance::new(Mat4::IDENTITY, unlit));
        }
        if let (Some(outline), Some((x, y)), false) = (self.outline, hovered, self.detailed) {
            // A flat frame, at the height of the tile's middle.
            let ground = self.relief.height(x as f32 + 0.5, y as f32 + 0.5);
            let at = Mat4::from_translation(Vec3::new(x as f32, ground + OUTLINE_LIFT, y as f32));
            frame.push_props(outline, [PropInstance::new(at, unlit)]);
        }

        // On screen, with a margin of two tiles' worth of pixels for the props' height.
        let margin = 2.0 * camera.zoom();
        let viewport = camera.viewport();
        let visible = |position: Vec3| {
            let clip = clip_from_world * position.extend(1.0);
            let ndc = clip.xy() / clip.w;
            let x = (ndc.x + 1.0) / 2.0 * viewport.x;
            let y = (1.0 - ndc.y) / 2.0 * viewport.y;
            x > -margin && x < viewport.x + margin && y > -margin && y < viewport.y + margin * 2.0
        };
        let share = thinning_share(camera.zoom());
        for batch in self.batches.iter().chain(&self.sprite_batches) {
            frame.push_props(
                batch.model,
                batch
                    .props
                    .iter()
                    .filter(|prop| prop.rank < share && visible(prop.position))
                    .map(|prop| prop.instance),
            );
        }
    }

    /// Frees the GPU copies of the models.
    pub fn release(&self, scene: &mut SceneRenderer) {
        scene.clear_ground_detail();
        for model in self
            .uploaded
            .iter()
            .chain(&self.ground)
            .chain(&self.outline)
        {
            scene.release_model(*model);
        }
    }
}

/// Where every prop goes: each rule on each tile of its terrain (tiles in `reserved`
/// stay clear), decided by a hash of the tile and the rule.
fn place(
    map: &TerrainMap,
    reserved: &[(usize, usize)],
    rules: &[Rule],
    kinds: &[PropKind],
) -> Vec<Placement> {
    // Rules in patches: each tile's density 0..1, from a noise whose threshold leaves the
    // rule's `cover` of its terrain's tiles inside, thinning over `edge` at the rims.
    let densities: Vec<Option<Vec<f32>>> = rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            if rule.cover >= 1.0 {
                return None;
            }
            let noise = |x: usize, y: usize| {
                let tile = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                patch_noise(tile / rule.patch, 700 + index as u32 * 13)
            };
            let mut on: Vec<f32> = (0..map.height())
                .flat_map(|y| (0..map.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| map.get(x, y) == Some(rule.terrain))
                .map(|(x, y)| noise(x, y))
                .collect();
            if on.is_empty() || rule.cover <= 0.0 {
                return Some(vec![0.0; map.width() * map.height()]);
            }
            on.sort_by(f32::total_cmp);
            let rank = ((1.0 - rule.cover) * (on.len() - 1) as f32).round() as usize;
            let threshold = on[rank.min(on.len() - 1)];
            let soft = (rule.edge * 0.25).max(1e-3);
            Some(
                (0..map.height())
                    .flat_map(|y| (0..map.width()).map(move |x| (x, y)))
                    .map(|(x, y)| smoothstep(threshold - soft, threshold + soft, noise(x, y)))
                    .collect(),
            )
        })
        .collect();
    let mut out = Vec::new();
    for y in 0..map.height() {
        for x in 0..map.width() {
            if reserved.contains(&(x, y)) {
                continue;
            }
            let Some(terrain) = map.get(x, y) else {
                continue;
            };
            for (index, rule) in rules.iter().enumerate() {
                if rule.terrain != terrain {
                    continue;
                }
                let salt = |n: u32| 1000 * index as u32 + n;
                let h = |n: u32| hash(x, y, salt(n));
                let density = densities[index]
                    .as_ref()
                    .map_or(1.0, |density| density[y * map.width() + x]);
                if h(0) >= rule.chance * density {
                    continue;
                }
                let middle = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                for copy in 0..rule.per_tile as u32 {
                    let n = 10 + copy * 10;
                    // Copies of one tile spread around its middle, then jitter.
                    let around = if rule.per_tile > 1 {
                        let angle =
                            std::f32::consts::TAU * (copy as f32 / rule.per_tile as f32 + h(1));
                        Vec2::new(angle.cos(), angle.sin()) * rule.spread * 0.6
                    } else {
                        Vec2::ZERO
                    };
                    let jitter = Vec2::new(h(n) - 0.5, h(n + 1) - 0.5) * 2.0 * rule.spread * 0.5;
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
                    out.push(Placement {
                        kind,
                        position: middle + around + jitter,
                        turn,
                        scale: Vec2::new(across, up),
                        tint: [bright; 3],
                    });
                }
            }
        }
    }
    out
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

/// The sprite turn (0..SPRITE_TURNS) nearest a prop's turn.
fn nearest_turn(turn: f32) -> usize {
    let step = std::f32::consts::TAU / SPRITE_TURNS as f32;
    ((turn / step).round() as i64).rem_euclid(SPRITE_TURNS as i64) as usize
}

fn turn_angle(turn: usize) -> f32 {
    turn as f32 * std::f32::consts::TAU / SPRITE_TURNS as f32
}

/// The cell framing that fits `model` at every sprite turn, seen through `rotation`.
fn sprite_frame(model: &SkinnedModel, rotation: Mat4) -> SpriteFrame {
    let bounds = model.bounds();
    let corners = (0..8).map(|i| {
        Vec3::new(
            if i & 1 == 0 {
                bounds.min.x
            } else {
                bounds.max.x
            },
            if i & 2 == 0 {
                bounds.min.y
            } else {
                bounds.max.y
            },
            if i & 4 == 0 {
                bounds.min.z
            } else {
                bounds.max.z
            },
        )
    });
    let (mut half_width, mut low, mut high) = (0.0f32, f32::MAX, f32::MIN);
    for turn in 0..SPRITE_TURNS {
        let turned = rotation * Mat4::from_rotation_y(turn_angle(turn));
        for corner in corners.clone() {
            let p = turned.transform_point3(corner);
            half_width = half_width.max(p.x.abs());
            low = low.min(p.y);
            high = high.max(p.y);
        }
    }
    // A little room so mipmaps do not bleed between cells.
    let half = (half_width.max((high - low) / 2.0) * 1.04).max(1e-3);
    SpriteFrame {
        half,
        center_y: (low + high) / 2.0,
        stretch: 1.0,
    }
}

/// The light sprites are baked in: the map's sun and ambient, in the view frame
/// `rotation` leads to. No rim light: on thin branches it outweighs their own color once
/// a sprite is drawn small, turning a charred tree gray.
fn sprite_light(rotation: Mat4) -> SceneLight {
    SceneLight {
        direction: rotation.transform_vector3(sun()),
        ambient: AMBIENT,
        rim: 0.0,
    }
}

/// How an atlas is cut: `size` x `size` texels, `columns` x `columns` square cells
/// (`size / columns` texels each), row by row from the top left; and how many cells one
/// look takes: one per turn ([`SPRITE_TURNS`]), or one shown at every turn (a picture).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AtlasLayout {
    size: u32,
    columns: u32,
    turns: u32,
}

impl AtlasLayout {
    /// The cell of a look starting at cell `first` that turn `turn` shows.
    fn cell(self, first: u32, turn: u32) -> u32 {
        first + turn % self.turns.max(1)
    }
}

/// Uploads the [`SPRITE_TURNS`] quads of one kind, cells `first..` of an atlas (see
/// [`sprite_model`]): the first quad carries `atlas` (if given), the others share it by
/// `key`. Quads that cannot be built are reported and left out.
#[allow(clippy::too_many_arguments)]
fn sprite_quads(
    frame: SpriteFrame,
    layout: AtlasLayout,
    first: u32,
    mut atlas: Option<RgbaImage>,
    key: &str,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut SceneRenderer,
    uploaded: &mut Vec<ModelId>,
) -> Vec<ModelId> {
    (0..SPRITE_TURNS as u32)
        .filter_map(|turn| {
            let image = atlas
                .take()
                .unwrap_or_else(|| RgbaImage::solid(1, 1, [0; 4]));
            match sprite_model(frame, layout, layout.cell(first, turn), image, key) {
                Ok(model) => {
                    let id = scene.create_static_model(device, queue, &model);
                    uploaded.push(id);
                    Some(id)
                }
                Err(problem) => {
                    tracing::error!("a sprite cannot be built: {problem}");
                    None
                }
            }
        })
        .collect()
}

/// Bakes `model` (uploaded as `id`) into an atlas of its own, `cell` texels per sprite
/// turn, the fewest square columns that hold them all, filled from the top left: lit and
/// framed exactly as sprites baked when a map loads. For models too heavy to ship or
/// load in the game (see [`BakedSprites`]); the description's `atlas` is left empty.
#[cfg_attr(not(feature = "bake-tool"), allow(dead_code))]
pub fn bake_sprites(
    model: &SkinnedModel,
    id: ModelId,
    cell: u32,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut SceneRenderer,
) -> Result<(RgbaImage, BakedSprites), String> {
    let columns = (SPRITE_TURNS as f32).sqrt().ceil() as u32;
    let size = cell.max(1) * columns;
    let rotation = IsoCamera::rotation_at(START_YAW);
    let frame = sprite_frame(model, rotation);
    let cells: Vec<AtlasCell> = (0..SPRITE_TURNS)
        .map(|turn| AtlasCell {
            model: id,
            cell_from_model: cell_from_model(frame, rotation, turn),
        })
        .collect();
    let atlas = scene.bake_atlas(
        device,
        queue,
        size,
        columns,
        &sprite_light(rotation),
        &cells,
    )?;
    let baked = BakedSprites {
        version: BAKED_VERSION,
        atlas: String::new(),
        size,
        columns,
        turns: SPRITE_TURNS,
        half: frame.half,
        center_y: frame.center_y,
        scale: 1.0,
        stretch: 1.0,
    };
    Ok((atlas, baked))
}

/// Sprites baked beforehand, described by a small TOML file beside their atlas:
/// premultiplied RGBA (sRGB) in a lossless WebP, cut as [`AtlasLayout`] with one cell
/// per sprite turn from the top left, or a single cell shown at every turn (`turns = 1`:
/// a painted picture, made by the game's `--sprite-from-image` tool), and the framing of
/// every cell (model units: the cell's half side and the height of its middle above the
/// model's base).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BakedSprites {
    pub version: u32,
    /// The atlas image, relative to the description.
    pub atlas: String,
    pub size: u32,
    pub columns: u32,
    pub turns: usize,
    pub half: f32,
    pub center_y: f32,
    /// Drawn this many times its model's size (so looks of one kind made from different
    /// models match).
    #[serde(default = "one")]
    pub scale: f32,
    /// Drawn this many times taller than wide (rocks drawn as spikes).
    #[serde(default = "one")]
    pub stretch: f32,
}

const BAKED_VERSION: u32 = 1;

impl BakedSprites {
    /// The description as TOML.
    #[cfg_attr(not(any(test, feature = "bake-tool")), allow(dead_code))]
    pub fn to_toml(&self) -> String {
        format!(
            "# Sprites made by `disciples2_rust --bake-sprites` or `--sprite-from-image`;\n\
             # see src/game/world/scenery.rs.\n\
             version = {}\natlas = {:?}\nsize = {}\ncolumns = {}\nturns = {}\nhalf = {:?}\n\
             center_y = {:?}\nscale = {:?}\nstretch = {:?}\n",
            self.version,
            self.atlas,
            self.size,
            self.columns,
            self.turns,
            self.half,
            self.center_y,
            self.scale,
            self.stretch
        )
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let baked: Self = toml::from_str(text).map_err(|error| error.to_string())?;
        if baked.version != BAKED_VERSION {
            return Err(format!("unsupported version {}", baked.version));
        }
        if baked.turns != SPRITE_TURNS && baked.turns != 1 {
            return Err(format!(
                "{} turns baked, the game draws {SPRITE_TURNS} (or one picture for all)",
                baked.turns
            ));
        }
        let cells = (baked.columns as usize).pow(2);
        if baked.columns == 0 || cells < baked.turns || baked.size < baked.columns {
            return Err(format!(
                "{} turns do not fit {}x{} cells of a {} atlas",
                baked.turns, baked.columns, baked.columns, baked.size
            ));
        }
        let finite = [baked.half, baked.center_y, baked.scale, baked.stretch]
            .iter()
            .all(|value| value.is_finite());
        if !(finite && baked.half > 0.0 && baked.scale > 0.0 && baked.stretch > 0.0) {
            return Err("broken framing".into());
        }
        Ok(baked)
    }

    /// Reads the description at `path` and its atlas.
    fn load(path: &Path) -> Result<(Self, RgbaImage), String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let baked =
            Self::parse(&text).map_err(|problem| format!("{}: {problem}", path.display()))?;
        let image_path = path.parent().unwrap_or(Path::new("")).join(&baked.atlas);
        let atlas = assets::load_rgba(&image_path).map_err(|error| error.to_string())?;
        if (atlas.width, atlas.height) != (baked.size, baked.size) {
            return Err(format!(
                "{}: {}x{}, the description says {}",
                image_path.display(),
                atlas.width,
                atlas.height,
                baked.size
            ));
        }
        Ok((baked, atlas))
    }

    fn frame(&self) -> SpriteFrame {
        SpriteFrame {
            half: self.half * self.scale,
            center_y: self.center_y * self.scale,
            stretch: self.stretch,
        }
    }

    fn layout(&self) -> AtlasLayout {
        AtlasLayout {
            size: self.size,
            columns: self.columns,
            turns: self.turns as u32,
        }
    }
}

/// Model space → a cell's view frame (see `AtlasCell`): turned, seen through
/// `rotation`, centered and scaled so the frame's square fills -1..1.
fn cell_from_model(frame: SpriteFrame, rotation: Mat4, turn: usize) -> Mat4 {
    Mat4::from_scale(Vec3::splat(1.0 / frame.half))
        * Mat4::from_translation(Vec3::new(0.0, -frame.center_y, 0.0))
        * rotation
        * Mat4::from_rotation_y(turn_angle(turn))
}

/// The quad showing cell `cell` of a `layout` atlas (keyed `key`): in the view frame's
/// plane (x right, y up, model units, the base at the origin), textured as a baked
/// sprite. Cells are `size / columns` texels, as `SceneRenderer::bake_atlas` cuts them.
fn sprite_model(
    frame: SpriteFrame,
    layout: AtlasLayout,
    cell: u32,
    atlas: RgbaImage,
    key: &str,
) -> Result<SkinnedModel, String> {
    let columns = layout.columns.max(1);
    let side = (layout.size / columns) as f32 / layout.size.max(1) as f32;
    let (column, row) = ((cell % columns) as f32, (cell / columns) as f32);
    let (u0, v0) = (column * side, row * side);
    let (u1, v1) = (u0 + side, v0 + side);
    let (left, right) = (-frame.half, frame.half);
    // Stretched up from the base (y 0), which stays on the ground.
    let (bottom, top) = (
        (frame.center_y - frame.half) * frame.stretch,
        (frame.center_y + frame.half) * frame.stretch,
    );
    // What a sprite shows below its base (the near side of a bush, painted lower on
    // the screen than the point it stands on) would lie under the ground the quad
    // stands up from, hidden by it: moved towards the viewer far enough to clear the
    // flat ground. Along the view this changes the quad's depth only, not where it shows.
    let lift = (-bottom).max(0.0) / PITCH.tan();
    let corner = |x: f32, y: f32, u: f32, v: f32| SkinnedVertex {
        position: [x, y, lift],
        normal: [0.0, 0.0, 1.0],
        color: [1.0; 3],
        uv: [u, v],
        // 2: a baked sprite (premultiplied texture).
        texture_weight: 2.0,
        joints: [0; 4],
        weights: [1.0, 0.0, 0.0, 0.0],
    };
    let vertices = vec![
        corner(left, top, u0, v0),
        corner(right, top, u1, v0),
        corner(left, bottom, u0, v1),
        corner(right, bottom, u1, v1),
    ];
    let texture = ModelTexture {
        key: key.into(),
        image: atlas,
    };
    flat_model(vertices, vec![0, 2, 1, 1, 2, 3], Some(texture))
}

/// Loads the ground's surfaces and hands them to the 3D layer with where each lies; on
/// failure the ground stays painted. True when the surfaces are in place.
fn set_ground_surfaces(
    config: &GroundConfig,
    weights: &[RgbaImage; 2],
    shade: &RgbaImage,
    assets_dir: &Path,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut SceneRenderer,
) -> bool {
    let images = match load_ground_images(config, assets_dir) {
        Ok(images) => images,
        Err(problem) => {
            tracing::error!("the ground stays painted: {problem}");
            return false;
        }
    };
    let layers: Vec<GroundLayer<'_>> = images
        .iter()
        .zip(&config.layers)
        .map(|((color, normal), layer)| GroundLayer {
            color,
            normal,
            size: layer.size,
            glow: layer.glow,
            glow_depth: layer.glow_depth,
        })
        .collect();
    let [low, high] = weights;
    let detail = GroundDetail {
        layers: &layers,
        weights: [low, high],
        shade,
        brightness: config.brightness,
        relief: config.relief,
    };
    match scene.set_ground_detail(device, queue, &detail) {
        Ok(()) => true,
        Err(problem) => {
            tracing::error!("the ground stays painted: {problem}");
            false
        }
    }
}

/// Every surface's color and normal map, decoded side by side and brought to the first
/// color map's size (the GPU keeps them in arrays of one size).
fn load_ground_images(
    config: &GroundConfig,
    assets_dir: &Path,
) -> Result<Vec<(RgbaImage, RgbaImage)>, String> {
    let started = std::time::Instant::now();
    let loaded = std::thread::scope(|scope| {
        let workers: Vec<_> = config
            .layers
            .iter()
            .map(|layer| {
                scope.spawn(move || -> Result<(RgbaImage, RgbaImage), String> {
                    let load = |path: &str| {
                        assets::load_rgba(&assets_dir.join(path)).map_err(|e| e.to_string())
                    };
                    let mut color = load(&layer.color)?;
                    adjust_color(&mut color, layer.saturation, layer.tint);
                    Ok((color, load(&layer.normal)?))
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|_| Err("a ground texture failed to decode".into()))
            })
            .collect::<Result<Vec<_>, String>>()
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
        layers = config.layers.len(),
        ms = started.elapsed().as_millis(),
        "ground surfaces decoded"
    );
    Ok(fitted)
}

/// Changes an sRGB image's colors in linear light: towards gray by `saturation` (1
/// keeps them, 0 is gray of the same brightness), then times `tint`. Alpha unchanged.
pub(crate) fn adjust_color(image: &mut RgbaImage, saturation: f32, tint: [f32; 3]) {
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
/// follow the lands when they change. In each land its layers (those of the land and
/// those of none) are painted in turn, each covering its share of its terrains' area in
/// noise-shaped patches over the layers before it, and neighbouring lands blend across
/// their seams (see [`LandMap::shares`]). No layer lies on terrain none names (the
/// painted ground shows there). Softened across tile borders.
struct GroundWeights {
    /// Texels across and down: [`WEIGHT_TEXELS`] per tile.
    width: usize,
    height: usize,
    /// Each layer's land (see [`GroundLayerConfig::land`]).
    layer_lands: Vec<Option<usize>>,
    /// How much each layer lies on each texel before the lands share them out. Fixed
    /// when the map loads, so that converting a land never moves patches elsewhere.
    amounts: Vec<Vec<f32>>,
    /// The weights before softening.
    raw: Vec<[f32; MAX_GROUND_LAYERS]>,
    /// The weights: layers 0..4 in the first image's r, g, b, a, 4..8 in the second's.
    images: [RgbaImage; 2],
    /// What the ground shows: the weights, or on the way to them while a change of land
    /// spreads (see [`Spread`]); and whether it changed since it was uploaded.
    shown: [RgbaImage; 2],
    stale: bool,
}

/// The middle of weight texel (`x`, `y`), in tiles.
fn texel_point(x: usize, y: usize) -> Vec2 {
    (Vec2::new(x as f32, y as f32) + 0.5) / WEIGHT_TEXELS as f32
}

impl GroundWeights {
    /// The weights of `ground`'s layers over `map` shared out among `lands`.
    fn new(map: &TerrainMap, ground: &GroundConfig, lands: &LandMap) -> Self {
        let layers = &ground.layers[..ground.layers.len().min(MAX_GROUND_LAYERS)];
        let (width, height) = (map.width() * WEIGHT_TEXELS, map.height() * WEIGHT_TEXELS);
        let texels = width * height;
        // Every texel's middle, in tiles, and its terrain.
        let tiles: Vec<Vec2> = (0..texels)
            .map(|texel| texel_point(texel % width, texel / width))
            .collect();
        let terrain: Vec<Option<Terrain>> = (0..texels)
            .map(|texel| map.get(texel % width / WEIGHT_TEXELS, texel / width / WEIGHT_TEXELS))
            .collect();
        // Each land's share of every texel as the map starts: where a layer's patches
        // are measured.
        let mut shares = vec![vec![0.0f32; texels]; lands.count()];
        let mut texel_shares = [0.0f32; MAX_LANDS];
        for (texel, &point) in tiles.iter().enumerate() {
            lands.shares(point, &mut texel_shares);
            for (share, &value) in shares.iter_mut().zip(&texel_shares) {
                share[texel] = value;
            }
        }
        let amounts: Vec<Vec<f32>> = layers
            .iter()
            .map(|layer| {
                let on: Vec<bool> = terrain
                    .iter()
                    .map(|t| t.is_some_and(|t| layer.terrains.contains(&t)))
                    .collect();
                let land = layer.land.and_then(|land| shares.get(land));
                layer_amounts(layer, &on, &tiles, land.map(Vec::as_slice))
            })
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
                        if amount <= 0.0 || self.layer_lands[index].is_some_and(|own| own != land) {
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
/// terrains (`on`), all of it where it covers all, else its patches, where its noise is
/// highest; the threshold leaves `cover` of its area (of its land's core, `land` above
/// one half, when it has one) above it.
fn layer_amounts(
    layer: &GroundLayerConfig,
    on: &[bool],
    tiles: &[Vec2],
    land: Option<&[f32]>,
) -> Vec<f32> {
    if layer.cover <= 0.0 {
        return vec![0.0; on.len()];
    }
    if layer.cover >= 1.0 {
        return on.iter().map(|&on| if on { 1.0 } else { 0.0 }).collect();
    }
    let noise: Vec<f32> = tiles
        .iter()
        .map(|&tile| patch_noise(tile / layer.patch, layer.pattern))
        .collect();
    let mut area: Vec<f32> = (0..on.len())
        .filter(|&texel| on[texel] && land.is_none_or(|share| share[texel] >= 0.5))
        .map(|texel| noise[texel])
        .collect();
    if area.is_empty() {
        return vec![0.0; on.len()];
    }
    area.sort_by(f32::total_cmp);
    let rank = ((1.0 - layer.cover) * (area.len() - 1) as f32).round() as usize;
    let threshold = area[rank.min(area.len() - 1)];
    // The noise spans about 0.25 around the threshold; `edge` 1 fades over it.
    let soft = (layer.edge * 0.25).max(1e-3);
    noise
        .iter()
        .zip(on)
        .map(|(&n, &on)| {
            if on {
                smoothstep(threshold - soft, threshold + soft, n)
            } else {
                0.0
            }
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

/// Darkens the ground image under each prop with a soft disc, shifted away from the sun.
fn bake_shadows(
    ground: &mut RgbaImage,
    map_size: Vec2,
    placements: &[Placement],
    kinds: &[PropKind],
) {
    if map_size.x <= 0.0 || ground.width == 0 || ground.height == 0 {
        return;
    }
    let texels = ground.width as f32 / map_size.x;
    let away = -Vec2::new(sun().x, sun().z).normalize_or_zero();
    let (width, height) = (ground.width as i64, ground.height as i64);
    for placement in placements {
        let radius = placement.shadow(kinds);
        if radius <= 0.0 {
            continue;
        }
        let center = (placement.position + away * radius * 0.45) * texels;
        let reach = radius * texels;
        let (x0, x1) = (
            (center.x - reach).floor() as i64,
            (center.x + reach).ceil() as i64,
        );
        let (y0, y1) = (
            (center.y - reach).floor() as i64,
            (center.y + reach).ceil() as i64,
        );
        for py in y0.max(0)..y1.min(height) {
            for px in x0.max(0)..x1.min(width) {
                let d = Vec2::new(px as f32 + 0.5, py as f32 + 0.5).distance(center) / reach;
                if d >= 1.0 {
                    continue;
                }
                let falloff = (1.0 - d * d) * (1.0 - d * d);
                let keep = 1.0 - 0.42 * falloff;
                let index = ((py * width + px) * 4) as usize;
                for channel in &mut ground.pixels[index..index + 3] {
                    *channel = (*channel as f32 * keep) as u8;
                }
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
/// height (with its normal), textured with `image`.
fn ground_model(relief: &Relief, map_size: Vec2, image: RgbaImage) -> Result<SkinnedModel, String> {
    let (columns, rows) = relief.grid();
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

/// A square frame around one tile (0..1 on x and z), in its color.
fn outline_model() -> Result<SkinnedModel, String> {
    let w = OUTLINE_WIDTH;
    let bars = [
        (0.0, 0.0, 1.0, w),
        (0.0, 1.0 - w, 1.0, 1.0),
        (0.0, 0.0, w, 1.0),
        (1.0 - w, 0.0, 1.0, 1.0),
    ];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (x0, z0, x1, z1) in bars {
        let base = vertices.len() as u32;
        for (x, z) in [(x0, z0), (x1, z0), (x0, z1), (x1, z1)] {
            vertices.push(flat_vertex(
                Vec3::new(x, 0.0, z),
                OUTLINE_COLOR,
                [0.0; 2],
                0.0,
            ));
        }
        indices.extend([base, base + 2, base + 1, base + 1, base + 2, base + 3]);
    }
    flat_model(vertices, indices, None)
}

#[cfg(test)]
mod tests {
    use super::super::squad::{Cell, Squad};
    use super::*;

    const SAMPLE: &str = r#"
version = 1

[ground]
brightness = 1.5

[[ground.layers]]
color = "textures/ground/grass_color.webp"
normal = "textures/ground/grass_normal.webp"
size = 1.5
terrain = ["plains", "village"]

[[ground.layers]]
color = "textures/ground/soil_color.webp"
normal = "textures/ground/soil_normal.webp"
size = 0.8
terrain = ["Plains"]
cover = 0.3
patch = 2.0

[[kinds]]
name = "oak"
model = "models/oak.fbx"
shadow = 0.4
sprite = true

[[kinds]]
name = "house"
model = "models/house.fbx"
size = 1.3
always_drawn = true
faces_road = true

[[rules]]
terrain = "Plains"
kinds = ["oak"]
chance = 0.5
per_tile = 2
size = [0.8, 1.2]

[[rules]]
terrain = "village"
kinds = ["house"]
chance = 1.0
"#;

    fn sample_map() -> TerrainMap {
        TerrainMap::from_rows(&["....~", "..#=.", "....."])
    }

    /// `ground`'s weights over `map` as it starts.
    fn ground_weights(map: &TerrainMap, ground: &GroundConfig) -> [RgbaImage; 2] {
        let lands = LandMap::from_points(map.width(), map.height(), &ground.lands, ground.border);
        GroundWeights::new(map, ground, &lands).images
    }

    #[test]
    fn scenery_reads_its_kinds_rules_and_ground() {
        let config = SceneryConfig::parse(SAMPLE).unwrap();
        assert_eq!(config.kinds.len(), 2);
        assert!(config.kinds[0].sprite && !config.kinds[0].always_drawn);
        assert!(config.kinds[1].always_drawn && config.kinds[1].faces_road);
        assert_eq!(config.rules[0].terrain, Terrain::Plains);
        assert_eq!(config.rules[1].terrain, Terrain::Village);
        assert_eq!(config.rules[1].kinds, [1]);
        let ground = config.ground.as_ref().unwrap();
        assert_eq!((ground.brightness, ground.relief), (1.5, 1.0));
        assert_eq!(ground.layers.len(), 2);
        assert_eq!(
            ground.layers[0].terrains,
            [Terrain::Plains, Terrain::Village]
        );
        assert_eq!(
            (ground.layers[0].cover, ground.layers[0].patch),
            (1.0, default_patch())
        );
        assert_eq!((ground.layers[1].cover, ground.layers[1].patch), (0.3, 2.0));
        // A ground without layers is none.
        let bare = SceneryConfig::parse("version = 1\n[ground]\nbrightness = 2.0").unwrap();
        assert_eq!(bare.ground, None);
        // Nothing at all is a valid, empty scenery.
        assert_eq!(
            SceneryConfig::parse("version = 1").unwrap(),
            SceneryConfig::default()
        );
        for broken in [
            "version = 2",
            "version = 1\n[[rules]]\nterrain = \"lava\"\nkinds = []\nchance = 1.0",
            "version = 1\n[[rules]]\nterrain = \"plains\"\nkinds = [\"ghost\"]\nchance = 1.0",
            "version = 1\nunknown = 3",
            "version = 1\n[[ground.layers]]\ncolor = \"c\"\nnormal = \"n\"\nsize = 1.0\nterrain = [\"lava\"]",
        ] {
            assert!(SceneryConfig::parse(broken).is_err(), "{broken}");
        }
        let missing = SceneryConfig::load(Path::new("does/not/exist/scenery.toml"));
        assert_eq!(missing, SceneryConfig::default());
    }

    #[test]
    fn rules_place_props_on_their_terrain_and_stay_put() {
        let config = SceneryConfig::parse(SAMPLE).unwrap();
        let map = sample_map();
        let placements = place(&map, &[(0, 0)], &config.rules, &config.kinds);
        assert_eq!(
            placements,
            place(&map, &[(0, 0)], &config.rules, &config.kinds)
        );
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
        let config = SceneryConfig::parse(SAMPLE).unwrap();
        let placements = place(&sample_map(), &[], &config.rules, &config.kinds);
        for placement in &placements {
            let rank = thinning_rank(placement, &config.kinds);
            assert!((0.0..1.0).contains(&rank));
            if placement.kind == 1 {
                assert_eq!(rank, 0.0);
            }
        }
    }

    /// A unit box standing on the origin, as a model.
    fn box_model() -> SkinnedModel {
        let corners: Vec<SkinnedVertex> = (0..8)
            .map(|i| {
                let p = Vec3::new(
                    if i & 1 == 0 { -0.5 } else { 0.5 },
                    if i & 2 == 0 { 0.0 } else { 2.0 },
                    if i & 4 == 0 { -0.5 } else { 0.5 },
                );
                flat_vertex(p, [1.0; 3], [0.0; 2], 0.0)
            })
            .collect();
        flat_model(corners, vec![0, 1, 2, 4, 5, 6, 3, 7, 2], None).unwrap()
    }

    #[test]
    fn sprites_take_the_nearest_turn_and_fill_their_cells() {
        assert_eq!(nearest_turn(0.0), 0);
        assert_eq!(nearest_turn(std::f32::consts::TAU - 0.01), 0);
        assert_eq!(nearest_turn(turn_angle(2) + 0.1), 2);
        assert_eq!(nearest_turn(-turn_angle(1)), SPRITE_TURNS - 1);
        let model = box_model();
        let rotation = IsoCamera::rotation_at(START_YAW);
        let frame = sprite_frame(&model, rotation);
        let bounds = model.bounds();
        for turn in 0..SPRITE_TURNS {
            let cell = cell_from_model(frame, rotation, turn);
            for i in 0..8 {
                let corner = Vec3::new(
                    if i & 1 == 0 {
                        bounds.min.x
                    } else {
                        bounds.max.x
                    },
                    if i & 2 == 0 {
                        bounds.min.y
                    } else {
                        bounds.max.y
                    },
                    if i & 4 == 0 {
                        bounds.min.z
                    } else {
                        bounds.max.z
                    },
                );
                let p = cell.transform_point3(corner);
                assert!(p.x.abs() <= 1.0 && p.y.abs() <= 1.0, "{p}");
                assert!(p.z.abs() <= 2.0, "{p}");
            }
        }
        // The quad covers its own cell of the atlas, second row first.
        let layout = AtlasLayout {
            size: ATLAS_SIZE,
            columns: ATLAS_COLUMNS,
            turns: SPRITE_TURNS as u32,
        };
        let quad =
            sprite_model(frame, layout, 11, RgbaImage::solid(1, 1, [0; 4]), "atlas").unwrap();
        let side = (ATLAS_SIZE / ATLAS_COLUMNS) as f32 / ATLAS_SIZE as f32;
        for vertex in quad.vertices() {
            for c in vertex.uv {
                assert!((side - 1e-5..=2.0 * side + 1e-5).contains(&c), "{c}");
            }
            assert_eq!(vertex.texture_weight, 2.0);
        }
    }

    #[test]
    fn shadows_darken_under_props_only() {
        let config = SceneryConfig::parse(SAMPLE).unwrap();
        let mut ground = RgbaImage::solid(40, 40, [200, 200, 200, 255]);
        let oak = Placement {
            kind: 0,
            position: Vec2::new(5.0, 5.0),
            turn: 0.0,
            scale: Vec2::ONE,
            tint: [1.0; 3],
        };
        bake_shadows(&mut ground, Vec2::new(10.0, 10.0), &[oak], &config.kinds);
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

    #[test]
    fn surfaces_cover_their_share_of_their_terrain_and_spare_the_water() {
        let config = SceneryConfig::parse(SAMPLE).unwrap();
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
        let [low, high] = ground_weights(&map, config.ground.as_ref().unwrap());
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
        // No layer names water: it keeps its painted ground.
        assert_eq!(texel(19 * WEIGHT_TEXELS, 5 * WEIGHT_TEXELS), [0.0, 0.0]);
        // The same map always gets the same ground.
        assert_eq!(
            ground_weights(&map, config.ground.as_ref().unwrap())[0],
            low
        );
    }

    #[test]
    fn layers_of_one_field_nest_and_tints_change_only_color() {
        let layer = |cover, field: &str| {
            format!(
                "[[ground.layers]]
color = \"c\"
normal = \"n\"
size = 1.0
                 terrain = [\"plains\"]
cover = {cover}
patch = 3.0
edge = 0.0
{field}
"
            )
        };
        let text = format!(
            "version = 1
{}{}{}",
            layer(1.0, ""),
            layer(0.4, "field = \"dry\""),
            layer(0.15, "field = \"dry\""),
        );
        let config = SceneryConfig::parse(&text).unwrap();
        let layers = &config.ground.as_ref().unwrap().layers;
        assert_eq!(layers[1].pattern, layers[2].pattern);
        assert_ne!(layers[0].pattern, layers[1].pattern);
        let rows = vec!["........................"; 24];
        let map = TerrainMap::from_rows(&rows);
        let [low, _] = ground_weights(&map, config.ground.as_ref().unwrap());
        // Wherever the small share lies, the large one lay first: the small one sits
        // inside it, and grass (layer 0) is gone there.
        let inside = low
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|texel| texel[2] > 200)
            .count();
        assert!(inside > 0);
        assert!(
            low.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|texel| texel[2] > 200)
                .all(|texel| texel[0] < 30),
        );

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

    #[test]
    fn lands_share_out_the_map_with_wandering_blended_borders() {
        let text = "version = 1
[ground]
lands = [[6.0, 12.0], [18.0, 12.0]]
border = 1.5
[[ground.layers]]
color = \"c\"
normal = \"n\"
size = 1.0
terrain = [\"plains\"]
land = 1
[[ground.layers]]
color = \"c\"
normal = \"n\"
size = 1.0
terrain = [\"plains\"]
land = 2
glow = [1.0, 0.2, 0.0]
";
        let config = SceneryConfig::parse(text).unwrap();
        let ground = config.ground.as_ref().unwrap();
        assert_eq!(ground.lands, [Vec2::new(6.0, 12.0), Vec2::new(18.0, 12.0)]);
        assert_eq!(
            (ground.layers[0].land, ground.layers[1].land),
            (Some(0), Some(1))
        );
        assert_eq!(ground.layers[1].glow, [1.0, 0.2, 0.0]);
        let map = TerrainMap::from_rows(&vec!["........................"; 24]);
        let [low, _] = ground_weights(&map, ground);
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
        for broken in ["land = 3", "land = 0"] {
            let text = text.replacen("land = 2", broken, 1);
            assert!(SceneryConfig::parse(&text).is_err(), "{broken}");
        }
    }

    #[test]
    fn kinds_come_from_a_model_or_baked_sprites() {
        let text = "version = 1
[[kinds]]
name = \"oak\"
model = \"models/oak.fbx\"
[[kinds]]
name = \"tree\"
baked = \"models/tree/tree_sprites.toml\"
";
        let config = SceneryConfig::parse(text).unwrap();
        assert_eq!(
            config.kinds[0].source,
            KindSource::Model("models/oak.fbx".into())
        );
        assert!(!config.kinds[0].sprite);
        assert_eq!(
            config.kinds[1].source,
            KindSource::Baked("models/tree/tree_sprites.toml".into())
        );
        assert!(config.kinds[1].sprite, "baked sprites are sprites");
        for broken in [
            "version = 1\n[[kinds]]\nname = \"x\"",
            "version = 1\n[[kinds]]\nname = \"x\"\nmodel = \"a\"\nbaked = \"b\"",
        ] {
            assert!(SceneryConfig::parse(broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn baked_sprite_descriptions_round_trip_and_are_checked() {
        let baked = BakedSprites {
            version: BAKED_VERSION,
            atlas: "tree_sprites.webp".into(),
            size: 1536,
            columns: 3,
            turns: SPRITE_TURNS,
            half: 12.5,
            center_y: 9.25,
            scale: 1.0,
            stretch: 1.0,
        };
        assert_eq!(BakedSprites::parse(&baked.to_toml()).unwrap(), baked);
        // Scale and stretch size the quad: twice as big, half again as tall.
        let big = BakedSprites {
            scale: 2.0,
            stretch: 1.5,
            ..baked.clone()
        };
        let parsed = BakedSprites::parse(&big.to_toml()).unwrap();
        assert_eq!(parsed, big);
        let quad = sprite_model(
            parsed.frame(),
            parsed.layout(),
            0,
            RgbaImage::solid(1, 1, [0; 4]),
            "k",
        )
        .unwrap();
        let top = quad
            .vertices()
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        let right = quad
            .vertices()
            .iter()
            .map(|v| v.position[0])
            .fold(f32::MIN, f32::max);
        assert!((right - 25.0).abs() < 1e-4, "{right}");
        assert!((top - (9.25 + 12.5) * 2.0 * 1.5).abs() < 1e-3, "{top}");
        let layout = baked.layout();
        assert_eq!((layout.size, layout.columns), (1536, 3));
        // Cell 4 of 3x3: the middle; its quad covers a third of the atlas each way.
        let quad = sprite_model(
            baked.frame(),
            layout,
            4,
            RgbaImage::solid(1, 1, [0; 4]),
            "k",
        )
        .unwrap();
        for vertex in quad.vertices() {
            for c in vertex.uv {
                assert!((1.0 / 3.0 - 1e-5..=2.0 / 3.0 + 1e-5).contains(&c), "{c}");
            }
        }
        for broken in [
            baked.to_toml().replace("turns = 6", "turns = 4"),
            baked.to_toml().replace("columns = 3", "columns = 2"),
            baked.to_toml().replace("half = 12.5", "half = 0.0"),
        ] {
            assert!(BakedSprites::parse(&broken).is_err(), "{broken}");
        }
        // One picture for every turn: each turn shows the look's first cell.
        let picture =
            BakedSprites::parse(&baked.to_toml().replace("turns = 6", "turns = 1")).unwrap();
        let cells: Vec<u32> = (0..SPRITE_TURNS as u32)
            .map(|turn| picture.layout().cell(0, turn))
            .collect();
        assert_eq!(cells, [0; SPRITE_TURNS]);
        assert_eq!(layout.cell(6, 4), 10);
        // A sprite reaching below its base stands out towards the viewer, enough that
        // its bottom clears flat ground; one that does not stays in its plane.
        for (center_y, lift) in [(0.5, 0.5 / PITCH.tan()), (1.5, 0.0)] {
            let frame = SpriteFrame {
                half: 1.0,
                center_y,
                stretch: 1.0,
            };
            let quad = sprite_model(frame, layout, 0, RgbaImage::solid(1, 1, [0; 4]), "k").unwrap();
            for vertex in quad.vertices() {
                assert!((vertex.position[2] - lift).abs() < 1e-5, "{center_y}");
            }
        }
    }

    /// The plain map's scenery parses; what it places by hand stands on the map, clear
    /// of its edges, and its swaying kinds are 3D models.
    #[test]
    fn the_plain_maps_props_stand_on_the_map() {
        let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps/plain");
        let config =
            SceneryConfig::parse(&std::fs::read_to_string(maps.join("scenery.toml")).unwrap())
                .unwrap();
        let map = TerrainMap::load(&maps.join("map.toml")).unwrap();
        let size = Vec2::new(map.width() as f32, map.height() as f32);
        assert!(!config.props.is_empty());
        for prop in &config.props {
            let inside = prop.position.min(size - prop.position);
            assert!(inside.min_element() >= PROP_EDGE_MARGIN, "{prop:?}");
        }
        for kind in config.kinds.iter().filter(|kind| kind.sway > 0.0) {
            assert!(matches!(kind.source, KindSource::Model(_)) && !kind.sprite);
        }
    }

    #[test]
    fn props_placed_by_hand_and_swaying_kinds_parse() {
        let text = "version = 1
[[kinds]]
name = \"bush\"
model = \"b.fbx\"
sway = 0.1
[[props]]
kind = \"bush\"
at = [3.5, 4.5]
turn = 90
size = 2.0
";
        let config = SceneryConfig::parse(text).unwrap();
        assert_eq!(config.kinds[0].sway, 0.1);
        let prop = config.props[0];
        assert_eq!(prop.kind, 0);
        assert_eq!(prop.position, Vec2::new(3.5, 4.5));
        assert!((prop.turn - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(prop.scale, Vec2::splat(2.0));
        // Props of unknown kinds, and sprites that sway, are refused.
        assert!(SceneryConfig::parse(&text.replace("kind = \"bush\"", "kind = \"oak\"")).is_err());
        let sprite = text.replace("sway = 0.1", "sway = 0.1\nsprite = true");
        assert!(SceneryConfig::parse(&sprite).is_err());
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
        let text = "version = 1
[ground]
lands = [[6.0, 12.0], [18.0, 12.0]]
border = 1.2
[[ground.layers]]
color = \"c\"
normal = \"n\"
size = 1.0
terrain = [\"plains\"]
land = 1
[[ground.layers]]
color = \"c\"
normal = \"n\"
size = 1.0
terrain = [\"plains\"]
land = 2
";
        let config = SceneryConfig::parse(text).unwrap();
        let ground = config.ground.as_ref().unwrap();
        let map = TerrainMap::from_rows(&vec!["........................"; 24]);
        let mut lands =
            LandMap::from_points(map.width(), map.height(), &ground.lands, ground.border);
        let mut weights = GroundWeights::new(&map, ground, &lands);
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
        let whole = GroundWeights::new(&map, ground, &lands);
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

    /// Props take their land's look, and a look per land only where the kind has one.
    #[test]
    fn props_show_their_lands_look_in_batches_by_look_and_turn() {
        assert_eq!(look_for(0, Some(2)), 0);
        assert_eq!(look_for(3, None), 0);
        assert_eq!(look_for(3, Some(0)), 1);
        assert_eq!(look_for(3, Some(2)), 3);
        assert_eq!(look_for(3, Some(3)), 0);
        let prop = |kind: usize, look: usize, turn: usize| SpriteProp {
            kind,
            turn: turn_angle(turn),
            position: Vec2::ZERO,
            look,
            base: Vec3::ZERO,
            size: Vec2::ONE,
            tint: [1.0; 4],
            rank: 0.0,
        };
        let looks = vec![
            None,
            Some(vec![
                vec![ModelId::unloaded(10), ModelId::unloaded(11)],
                vec![ModelId::unloaded(20), ModelId::unloaded(21)],
            ]),
        ];
        let props = [prop(1, 1, 0), prop(1, 0, 1), prop(1, 1, 0), prop(0, 0, 0)];
        let batches = group_sprites(&props, &looks, START_YAW);
        let summary: Vec<(ModelId, usize)> = batches
            .iter()
            .map(|batch| (batch.model, batch.props.len()))
            .collect();
        // Kind 0 has no sprites: its copies are left out.
        assert_eq!(
            summary,
            [(ModelId::unloaded(11), 1), (ModelId::unloaded(20), 2)]
        );
    }

    /// A camera turned by one sprite turn shows every copy at the turn before its own,
    /// with its quad standing square to the new line of sight.
    #[test]
    fn sprites_follow_the_cameras_turn() {
        let copy = SpriteProp {
            kind: 0,
            turn: turn_angle(2),
            position: Vec2::new(4.0, 6.0),
            look: 0,
            base: Vec3::new(4.0, 1.0, 6.0),
            size: Vec2::new(0.5, 0.75),
            tint: [1.0; 4],
            rank: 0.0,
        };
        assert_eq!(copy.shown_turn(START_YAW), 2);
        assert_eq!(copy.shown_turn(START_YAW + turn_angle(1)), 1);
        assert_eq!(copy.shown_turn(START_YAW - turn_angle(3)), 5);
        for yaw in [START_YAW, 2.0, -2.5] {
            let world_from_sprite = Mat4::from_cols_array_2d(&copy.instance(yaw).world_from_model);
            // The quad's own +Z (its face) points at the eye; its up stays upright-ish
            // (in the view's up) and its base is lifted towards the eye.
            let face = world_from_sprite.transform_vector3(Vec3::Z).normalize();
            assert!(
                face.abs_diff_eq(IsoCamera::eye_direction_at(yaw), 1e-5),
                "{face}"
            );
            let base = world_from_sprite.transform_point3(Vec3::ZERO);
            let lifted = copy.base + IsoCamera::eye_direction_at(yaw) * SPRITE_LIFT;
            assert!(base.abs_diff_eq(lifted, 1e-5));
        }
    }

    /// Every look of every baked kind of the plain map loads, and every turn's cell
    /// shows something. Looks kept out of the repository (`.gitignore`) may be missing.
    #[test]
    fn the_plain_maps_baked_looks_load() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let config = SceneryConfig::parse(
            &std::fs::read_to_string(assets.join("maps/plain/scenery.toml")).unwrap(),
        )
        .unwrap();
        let ignored = std::fs::read_to_string(root.join(".gitignore")).unwrap();
        let unpublished = |path: &str| {
            let path = format!("/assets/{path}");
            ignored
                .lines()
                .map(str::trim)
                .filter(|line| line.starts_with("/assets/"))
                .any(|line| path.starts_with(line))
        };
        let lands = config.ground.as_ref().unwrap().lands.len();
        let mut checked = 0;
        for kind in &config.kinds {
            let KindSource::Baked(own) = &kind.source else {
                continue;
            };
            if !kind.looks.is_empty() {
                assert_eq!(kind.looks.len(), lands, "a look per land");
            }
            for path in std::iter::once(own).chain(&kind.looks) {
                if unpublished(path) && !assets.join(path).is_file() {
                    continue;
                }
                let (baked, atlas) = BakedSprites::load(&assets.join(path)).unwrap();
                let cell = (baked.size / baked.columns) as usize;
                for turn in 0..baked.turns {
                    let (cx, cy) = (turn % baked.columns as usize, turn / baked.columns as usize);
                    let covered = (0..cell)
                        .flat_map(|y| (0..cell).map(move |x| (x, y)))
                        .filter(|&(x, y)| {
                            let at = ((cy * cell + y) * atlas.width as usize + cx * cell + x) * 4;
                            atlas.pixels[at + 3] > 128
                        })
                        .count();
                    assert!(covered > cell * cell / 100, "{path} turn {turn}: {covered}");
                }
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn rules_in_patches_cover_their_share() {
        let text = "version = 1
[[kinds]]
name = \"tree\"
model = \"t.fbx\"
[[rules]]
terrain = \"plains\"
kinds = [\"tree\"]
chance = 1.0
cover = 0.3
patch = 4.0
edge = 0.0
";
        let config = SceneryConfig::parse(text).unwrap();
        let map = TerrainMap::from_rows(&vec!["................................"; 32]);
        let placements = place(&map, &[], &config.rules, &config.kinds);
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

    #[test]
    fn looks_by_land_need_baked_sprites() {
        let text = "version = 1
[[kinds]]
name = \"tree\"
baked = \"a.toml\"
by_land = [\"b.toml\", \"c.toml\"]
";
        let config = SceneryConfig::parse(text).unwrap();
        assert_eq!(config.kinds[0].looks, ["b.toml", "c.toml"]);
        let model = "version = 1\n[[kinds]]\nname = \"t\"\nmodel = \"a\"\nby_land = [\"b\"]";
        assert!(SceneryConfig::parse(model).is_err());
    }

    #[test]
    fn figures_are_listed_with_their_tiles() {
        let text = "version = 1
[[figures]]
kind = \"paladin\"
at = [24, 24]
player = true
[[figures]]
kind = \"dragon\"
at = [28, 25]
";
        let config = SceneryConfig::parse(text).unwrap();
        let placed: Vec<(&str, (usize, usize), bool)> = config
            .figures()
            .iter()
            .map(|figure| (figure.kind.as_str(), figure.tile, figure.player))
            .collect();
        assert_eq!(
            placed,
            [("paladin", (24, 24), true), ("dragon", (28, 25), false)]
        );
        assert!(
            SceneryConfig::parse("version = 1")
                .unwrap()
                .figures()
                .is_empty()
        );
        assert!(SceneryConfig::parse("version = 1\n[[figures]]\nkind = \"hero\"").is_err());
    }

    #[test]
    fn figures_bring_their_squads() {
        let text = "version = 1
[[figures]]
kind = \"paladin\"
at = [24, 24]
cell = \"back top\"
squad = [{ kind = \"aegis_knight\", cell = \"front top\" }]
items = [\"warding_stone\"]
";
        let config = SceneryConfig::parse(text).unwrap();
        let figure = &config.figures()[0];
        assert_eq!(figure.cell.as_deref(), Some("back top"));
        assert_eq!(figure.items, ["warding_stone"]);
        assert_eq!(
            figure.squad,
            [UnitPlacement {
                kind: "aegis_knight".into(),
                cell: "front top".into()
            }]
        );
        // The shipped map's squads all fit their leaders.
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps/plain/scenery.toml");
        let shipped = SceneryConfig::parse(&std::fs::read_to_string(shipped).unwrap()).unwrap();
        let mut units = 0;
        let mut items = 0;
        for figure in shipped.figures() {
            let leader = super::super::figure::kind_named(&figure.kind).expect("known kind");
            let cell = figure
                .cell
                .as_deref()
                .map_or(Some(Cell::FRONT_MIDDLE), Cell::parse)
                .expect("a place");
            let mut squad = Squad::new(leader, cell);
            for unit in &figure.squad {
                squad.add_named(&unit.kind, &unit.cell, None).unwrap();
                units += 1;
            }
            for item in &figure.items {
                assert!(super::super::items::named(item).is_some(), "{item}");
                items += 1;
            }
        }
        assert!(units > 0);
        assert!(items > 0, "someone on the map has items to win");
        // Its capital stands on open ground, its garrison fits.
        let capital = shipped.capital().expect("the shipped map has a capital");
        let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps/plain");
        let map = TerrainMap::load(&maps.join("map.toml")).unwrap();
        let (x, y) = capital.tile;
        assert!(super::super::path::walkable(map.get(x, y).unwrap()));
        assert!(
            shipped
                .figures()
                .iter()
                .all(|figure| figure.tile != capital.tile)
        );
        let mut garrison = super::super::squad::Garrison::default();
        for unit in &capital.garrison {
            garrison.add_named(&unit.kind, &unit.cell, None).unwrap();
        }
        assert!(!garrison.units().is_empty());
        // Its sites are of known kinds, each on open ground of its own, away from the
        // capital; one is held by a neutral standing on it.
        let sites = shipped.sites();
        assert!(sites.len() >= 3);
        for (index, site) in sites.iter().enumerate() {
            assert!(
                super::super::economy::SiteKind::named(&site.kind).is_some(),
                "{}",
                site.kind
            );
            let (x, y) = site.tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(site.tile, capital.tile);
            assert!(sites[..index].iter().all(|other| other.tile != site.tile));
        }
        assert!(sites.iter().any(|site| {
            shipped
                .figures()
                .iter()
                .any(|figure| !figure.player && figure.tile == site.tile)
        }));
        // Its cities stand on open ground of their own, their garrisons fit their
        // levels' places and guard them.
        let cities = shipped.cities();
        assert!(!cities.is_empty());
        for (index, placement) in cities.iter().enumerate() {
            let (x, y) = placement.tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(placement.tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != placement.tile));
            assert!(
                cities[..index]
                    .iter()
                    .all(|other| other.tile != placement.tile)
            );
            assert!(
                shipped
                    .figures()
                    .iter()
                    .all(|figure| figure.tile != placement.tile)
            );
            let mut city = super::super::economy::City::new(placement.tile, placement.level, None);
            assert_eq!(city.level(), placement.level);
            for unit in &placement.garrison {
                city.garrison
                    .add_named(&unit.kind, &unit.cell, None)
                    .unwrap();
            }
            assert!(!city.unguarded());
        }
        // Its treasures and bags of goods lie on open ground of their own, away from the
        // capital, the sites and the cities; each holds something known; a neutral guards
        // one of them by standing on it, others lie open.
        let treasures = shipped.treasures();
        let guarded = |tile: (usize, usize)| {
            shipped
                .figures()
                .iter()
                .any(|figure| !figure.player && figure.tile == tile)
        };
        assert!(
            treasures
                .iter()
                .any(|treasure| matches!(treasure.hoard, HoardPlacement::Riches { .. }))
        );
        assert!(
            treasures
                .iter()
                .any(|treasure| matches!(treasure.hoard, HoardPlacement::Goods(_)))
        );
        assert!(treasures.iter().any(|treasure| guarded(treasure.tile)));
        assert!(treasures.iter().any(|treasure| !guarded(treasure.tile)));
        for (index, treasure) in treasures.iter().enumerate() {
            let (x, y) = treasure.tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(treasure.tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != treasure.tile));
            assert!(cities.iter().all(|city| city.tile != treasure.tile));
            assert!(
                treasures[..index]
                    .iter()
                    .all(|other| other.tile != treasure.tile)
            );
            assert!(
                shipped
                    .figures()
                    .iter()
                    .all(|figure| !figure.player || figure.tile != treasure.tile)
            );
            match &treasure.hoard {
                HoardPlacement::Riches { gold, mana } => {
                    assert!(*gold > 0 || mana.values().any(|&amount| amount > 0));
                    for kind in mana.keys() {
                        assert!(super::super::economy::Mana::named(kind).is_some(), "{kind}");
                    }
                }
                HoardPlacement::Goods(items) => {
                    assert!(!items.is_empty());
                    for item in items {
                        assert!(super::super::items::named(item).is_some(), "{item}");
                    }
                }
            }
        }
    }

    #[test]
    fn treasures_and_bags_are_listed_treasures_first() {
        let text = "version = 1
[[bags]]
at = [26, 23]
items = [\"warding_stone\", \"healing_draught\"]
[[treasures]]
at = [25, 22]
gold = 150
[[treasures]]
at = [22, 21]
mana = { dawn = 15 }
";
        let config = SceneryConfig::parse(text).unwrap();
        assert_eq!(
            config.treasures(),
            [
                TreasurePlacement {
                    tile: (25, 22),
                    hoard: HoardPlacement::Riches {
                        gold: 150,
                        mana: BTreeMap::new(),
                    },
                },
                TreasurePlacement {
                    tile: (22, 21),
                    hoard: HoardPlacement::Riches {
                        gold: 0,
                        mana: BTreeMap::from([("dawn".to_owned(), 15)]),
                    },
                },
                TreasurePlacement {
                    tile: (26, 23),
                    hoard: HoardPlacement::Goods(vec![
                        "warding_stone".to_owned(),
                        "healing_draught".to_owned(),
                    ]),
                },
            ]
        );
        // A bag holds items only, a treasure riches only.
        assert!(SceneryConfig::parse("version = 1\n[[bags]]\nat = [1, 1]\ngold = 5").is_err());
        assert!(
            SceneryConfig::parse("version = 1\n[[treasures]]\nat = [1, 1]\nitems = []").is_err()
        );
    }

    #[test]
    fn hills_share_their_height_maps_and_need_one() {
        let text = "version = 1
[heights]
map = \"a.webp\"
[[heights.hills]]
at = [4, 5]
[[heights.hills]]
at = [9, 9]
map = \"b.webp\"
peak = 2
turn = 90
[[heights.hills]]
at = [1, 1]
map = \"a.webp\"
";
        let heights = SceneryConfig::parse(text).unwrap().heights.unwrap();
        assert_eq!(heights.maps, ["a.webp", "b.webp"]);
        let maps: Vec<usize> = heights.hills.iter().map(|hill| hill.map).collect();
        assert_eq!(maps, [0, 1, 0]);
        let second = heights.hills[1];
        assert_eq!((second.at, second.peak), (Vec2::new(9.0, 9.0), 2.0));
        assert!((second.turn - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(heights.hills[0].size, default_hill_size());
        let no_map = "version = 1
[heights]
[[heights.hills]]
at = [4, 5]";
        assert!(SceneryConfig::parse(no_map).is_err());
        assert_eq!(
            SceneryConfig::parse(
                "version = 1
[heights]"
            )
            .unwrap()
            .heights,
            None
        );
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
        let outline = outline_model().unwrap();
        assert!(
            outline
                .bounds()
                .max
                .abs_diff_eq(Vec3::new(1.0, 0.0, 1.0), 1e-5)
        );
        assert!(outline.vertices().iter().all(|v| v.texture_weight == 0.0));
    }
}
