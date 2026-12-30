//! What every map is made of: the lands (the look of their ground, what grows on them by
//! itself, their weather) and the props, the 3D models that stand on the ground. A map
//! only says which land each of its tiles is and where things stand (see
//! `super::map_file`), so a new map, laid out by hand or by a program, has all of them at
//! once, and a change here shows on every map.
//!
//! It is data (see `super::data`): `assets/data/lands.toml` and `assets/data/props.toml`.
//!
//! - A **prop** is a model with its size, how deep it sits in the ground, its contact
//!   shadow, whether it is always drawn however far the camera zooms out, or turned to face
//!   a road beside it, and simpler models for when the camera is far. Its other **looks**
//!   (dried up, charred, bare…) are kinds of their own, named "<look>_<prop>".
//! - A **land** has one or more surfaces of ground with real depth, painted one over the
//!   other, each in patches of a given share and size; the rules of what **grows** there:
//!   which props, how often, how many per tile, how big, in what patches; and maybe
//!   snowstorms. Whatever is not the ground itself is a prop.

use serde::Deserialize;

use super::data::{DataError, LANDS, PROPS, wrong};
use super::lands::MAX_LANDS;
use super::map::Terrain;
use super::snowstorms::SnowstormRules;
use crate::engine::render::scene_renderer::MAX_GROUND_LAYERS;

/// Most props one rule stands on a tile.
const MAX_PER_TILE: usize = 25;
/// The most flakes a storm may have over a tile.
const MAX_FLAKES_PER_TILE: f32 = 200.0;

/// `lands.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LandsFile {
    /// Multiplies the lit surfaces' colors (photographed albedo is dark).
    #[serde(default = "one")]
    brightness: f32,
    /// Scales the slopes of the surfaces' normal maps.
    #[serde(default = "one")]
    relief: f32,
    /// A texture that sharpens the surfaces from close by (see their `grain`): the grain of
    /// soil and stone.
    #[serde(default)]
    fine: Option<String>,
    /// About how wide the blend between two neighbouring lands is, tiles.
    #[serde(default = "default_border")]
    border: f32,
    #[serde(default)]
    pub(super) land: Vec<LandEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LandEntry {
    pub(super) key: String,
    pub(super) name: String,
    pub(super) uk: String,
    /// The letter that stands for it in the rows of a map's file.
    letter: char,
    /// Its ground, painted in order, each surface over the ones before.
    #[serde(default)]
    ground: Vec<SurfaceEntry>,
    #[serde(default)]
    grows: Vec<RuleEntry>,
    #[serde(default)]
    snowstorms: Option<SnowstormsEntry>,
}

/// The snowstorms that blow over a land now and then (see `super::snowstorms`); each pair is
/// the least and the most.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnowstormsEntry {
    /// Tiles from a storm's middle to its rim.
    radius: [f32; 2],
    /// How long one blows.
    seconds: [f32; 2],
    /// The quiet between two of them, seconds.
    calm: [f32; 2],
    /// Flakes in the air over a tile.
    flakes: f32,
}

impl SnowstormsEntry {
    /// Its rules, over `land` (0-based); the error says what is wrong.
    fn rules(&self, land: usize) -> Result<SnowstormRules, String> {
        let pairs = [
            ("radius", self.radius, 1.0),
            ("seconds", self.seconds, 1.0),
            ("calm", self.calm, 0.0),
        ];
        for (name, [least, most], from) in pairs {
            if !(least >= from && most >= least && most.is_finite()) {
                return Err(format!(
                    "snowstorms: {name} = [{least}, {most}] is not a least and a most from {from}"
                ));
            }
        }
        if !(0.0..=MAX_FLAKES_PER_TILE).contains(&self.flakes) {
            return Err(format!(
                "snowstorms: flakes = {} is not within 0 and {MAX_FLAKES_PER_TILE}",
                self.flakes
            ));
        }
        Ok(SnowstormRules {
            land,
            radius: self.radius,
            seconds: self.seconds,
            calm: self.calm,
            flakes: self.flakes,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SurfaceEntry {
    /// Color and normal textures, relative to the assets directory (as
    /// `examples/import_ground_textures.rs` makes them).
    color: String,
    normal: String,
    /// Tiles one repeat of the textures covers.
    size: f32,
    /// Terrain names the surface lies on (open ground when not given).
    #[serde(default = "plains")]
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
    /// How colorful (0: gray, 1: as photographed), applied before `tint`.
    #[serde(default = "one")]
    saturation: f32,
    /// Multiplies the color (linear), to match surfaces photographed apart.
    #[serde(default = "white")]
    tint: [f32; 3],
    /// Tiles from its lowest place to its highest (as `examples/make_land_surfaces.rs`
    /// prints it); 0: flat as a picture.
    #[serde(default)]
    depth: f32,
    /// 0..1: how far its tiling may turn it about; less for surfaces with a direction.
    #[serde(default = "one")]
    turn: f32,
    /// How strongly it shines where its color texture's alpha says so (lava); 0: not.
    #[serde(default)]
    glow: f32,
    /// 0..1: how much snow the wind blows over it, and how much mist lies on it.
    #[serde(default)]
    drift: f32,
    #[serde(default)]
    mist: f32,
    /// How strongly (0..1) the fine grain shows on it, but for its grass.
    #[serde(default)]
    grain: f32,
}

/// `props.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PropsFile {
    #[serde(default)]
    prop: Vec<PropEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PropEntry {
    key: String,
    /// An FBX model, relative to the assets directory.
    model: String,
    /// Its other looks: each makes one more kind, "<look>_<key>", the same in everything
    /// but its pictures, `<picture>_<look>_color` beside its own `<picture>_color`.
    #[serde(default)]
    looks: Vec<String>,
    /// Simpler ones drawn in its place as the camera draws back.
    #[serde(default)]
    far: Vec<FarEntry>,
    #[serde(default = "one")]
    size: f32,
    /// How much of its foot the ground hides, model units: a tuft whose outer blades begin
    /// above its lowest one would seem to float otherwise.
    #[serde(default)]
    sink: f32,
    /// Contact shadow radius at size 1, tiles.
    #[serde(default)]
    shadow: f32,
    #[serde(default)]
    always_drawn: bool,
    #[serde(default)]
    faces_road: bool,
    /// How far the wind bends it: the share of its height its top moves at full gust
    /// (0: still).
    #[serde(default)]
    sway: f32,
    /// Whether it bends like grass, each blade from its own root; a bush, without it,
    /// sways as one crown.
    #[serde(default)]
    blades: bool,
}

/// A simpler model of a kind.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FarEntry {
    model: String,
    /// Drawn while the zoom (screen pixels per tile) is below this.
    below: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleEntry {
    /// The name of the places its props stand in (see [`Rule::places`]). Rules of one name
    /// share them, so that as a tile changes hands a plant of one land gives way to the
    /// other's on the very spot. They match as far as the rules' numbers do; a rule of a
    /// smaller `cover` keeps a part of the places, the same middles of the patches.
    places: String,
    /// Kind names, one picked per prop.
    kinds: Vec<String>,
    /// The terrain it grows on, by name (open ground when not given).
    #[serde(default = "one_plains")]
    terrain: String,
    /// 0..1: the share of the terrain's tiles that get props.
    chance: f32,
    #[serde(default = "one_count")]
    per_tile: usize,
    /// Whether they cover the tile evenly, like a lawn, in rows and columns shaken by
    /// `spread` (`per_tile` then rounds to a square number: 4, 9, 16, 25).
    #[serde(default)]
    even: bool,
    /// How far from the tile's middle a prop may stand (tiles).
    #[serde(default = "default_spread")]
    spread: f32,
    /// How far from the tile's middle the props of a tile may stand all together (tiles):
    /// with a small `spread` they make a bunch, and this keeps the bunches off the grid.
    #[serde(default)]
    stray: f32,
    /// Scale range on top of the kind's size.
    #[serde(default = "one_range")]
    size: [f32; 2],
    /// Height range relative to the width (1: as the model is).
    #[serde(default = "one_range")]
    stretch: [f32; 2],
    /// Brightness range.
    #[serde(default = "one_range")]
    tint: [f32; 2],
    /// Multiplies the models' colors (linear red, green, blue), to match the ground they
    /// grow on.
    #[serde(default = "white")]
    color: [f32; 3],
    /// 0..1: the share of its props that have snow lying on them (0: none), and how much
    /// of it (0..1 again, a range).
    #[serde(default)]
    snow: f32,
    #[serde(default = "default_snow_depth")]
    snow_depth: [f32; 2],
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

fn plains() -> Vec<String> {
    vec![one_plains()]
}
fn one_plains() -> String {
    Terrain::Plains.name().to_owned()
}
fn default_patch() -> f32 {
    4.0
}
fn default_snow_depth() -> [f32; 2] {
    [0.4, 0.8]
}
fn default_edge() -> f32 {
    0.3
}
fn default_border() -> f32 {
    1.5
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

/// A kind of prop: its model and how it stands and is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PropKind {
    /// The name maps call it by.
    pub key: String,
    /// The kind it is a look of; its own index if it is in its own look.
    pub own: usize,
    /// Its FBX model, relative to the assets directory.
    pub model: String,
    /// See [`PropEntry::looks`]; `None`: its own.
    pub look: Option<String>,
    /// See [`PropEntry::far`]: its simpler models, each with the zoom below which it is
    /// drawn, the farthest first.
    pub far: Vec<(String, f32)>,
    pub size: f32,
    /// See [`PropEntry::sink`].
    pub sink: f32,
    pub shadow: f32,
    pub always_drawn: bool,
    pub faces_road: bool,
    /// See [`PropEntry::sway`] and [`PropEntry::blades`].
    pub sway: f32,
    pub blades: bool,
}

/// What grows on a land by itself (see [`RuleEntry`]), with names resolved.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Rule {
    pub terrain: Terrain,
    /// 0-based.
    pub land: usize,
    /// The seed of its places, told by their name alone: what else grows, on this land or
    /// another, never moves them, so a map keeps its looks as lands and props are added.
    pub places: u32,
    pub kinds: Vec<usize>,
    pub chance: f32,
    pub per_tile: usize,
    pub even: bool,
    pub spread: f32,
    /// See [`RuleEntry::stray`].
    pub stray: f32,
    pub size: [f32; 2],
    pub stretch: [f32; 2],
    pub tint: [f32; 2],
    pub color: [f32; 3],
    /// See [`RuleEntry::snow`].
    pub snow: f32,
    pub snow_depth: [f32; 2],
    pub cover: f32,
    pub patch: f32,
    pub edge: f32,
}

/// One surface of a land's ground (see [`SurfaceEntry`]), with names resolved.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Surface {
    /// 0-based.
    pub land: usize,
    pub color: String,
    pub normal: String,
    pub size: f32,
    pub terrains: Vec<Terrain>,
    pub cover: f32,
    pub patch: f32,
    pub edge: f32,
    /// Seed of its patches.
    pub pattern: u32,
    pub saturation: f32,
    pub tint: [f32; 3],
    pub depth: f32,
    pub turn: f32,
    pub glow: f32,
    pub drift: f32,
    pub mist: f32,
    pub grain: f32,
}

/// The ground of all lands (see [`LandsFile`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Ground {
    pub brightness: f32,
    pub relief: f32,
    pub fine: Option<String>,
    pub border: f32,
    pub surfaces: Vec<Surface>,
}

/// A land, as players and maps know it.
#[derive(Debug, Clone, PartialEq)]
pub struct Land {
    pub key: &'static str,
    /// In English; the data has its Ukrainian.
    pub name: &'static str,
    /// The letter that stands for it in the rows of a map's file.
    pub letter: char,
}

/// The lands and the props, everything a map is made of.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Landscape {
    /// In the file's order: a land's number everywhere is its place here.
    pub lands: Vec<Land>,
    pub(super) kinds: Vec<PropKind>,
    pub(super) rules: Vec<Rule>,
    pub(super) ground: Ground,
    pub(super) snowstorms: Option<SnowstormRules>,
}

impl Landscape {
    /// What the two files hold; `lands` are the keys and names of the first's lands.
    pub(super) fn new(
        file: LandsFile,
        props: &PropsFile,
        lands: Vec<(&'static str, &'static str)>,
    ) -> Result<Self, DataError> {
        if file.land.len() > MAX_LANDS {
            let problem = format!("{} lands, at most {MAX_LANDS}", file.land.len());
            return Err(wrong(LANDS, &file.land[MAX_LANDS].key, problem));
        }
        let mut landscape = Self {
            lands: Vec::new(),
            kinds: prop_kinds(props)?,
            rules: Vec::new(),
            ground: Ground {
                brightness: file.brightness.max(0.0),
                relief: file.relief.max(0.0),
                fine: file.fine,
                border: file.border.max(0.05),
                surfaces: Vec::new(),
            },
            snowstorms: None,
        };
        for (index, (entry, (key, name))) in file.land.iter().zip(lands).enumerate() {
            let taken = |land: &Land| land.letter == entry.letter;
            if let Some(other) = landscape.lands.iter().find(|land| taken(land)) {
                let problem = format!("\"{}\" has the letter {:?} too", other.key, entry.letter);
                return Err(wrong(LANDS, key, problem));
            }
            landscape.lands.push(Land {
                key,
                name,
                letter: entry.letter,
            });
            for (place, surface) in entry.ground.iter().enumerate() {
                let pattern = seed_of(&format!("{key} {place}"));
                let surface = (surface.resolved(index, pattern))
                    .map_err(|problem| wrong(LANDS, key, problem))?;
                landscape.ground.surfaces.push(surface);
            }
            if landscape.ground.surfaces.len() > MAX_GROUND_LAYERS {
                let problem = format!(
                    "with it the lands have {} surfaces of ground, at most {MAX_GROUND_LAYERS}",
                    landscape.ground.surfaces.len()
                );
                return Err(wrong(LANDS, key, problem));
            }
            for rule in &entry.grows {
                let rule = (rule.resolved(index, &landscape.kinds))
                    .map_err(|problem| wrong(LANDS, key, problem))?;
                landscape.rules.push(rule);
            }
            if let Some(snowstorms) = &entry.snowstorms {
                if landscape.snowstorms.is_some() {
                    let problem = "snowstorms: another land has them, and only one may";
                    return Err(wrong(LANDS, key, problem));
                }
                let rules =
                    (snowstorms.rules(index)).map_err(|problem| wrong(LANDS, key, problem))?;
                landscape.snowstorms = Some(rules);
            }
        }
        Ok(landscape)
    }

    /// The kind called `key`.
    pub(super) fn kind_named(&self, key: &str) -> Option<usize> {
        kind_named(&self.kinds, key)
    }
}

fn kind_named(kinds: &[PropKind], key: &str) -> Option<usize> {
    kinds.iter().position(|kind| kind.key == key)
}

/// Each prop, and after it its other looks.
fn prop_kinds(file: &PropsFile) -> Result<Vec<PropKind>, DataError> {
    let mut kinds: Vec<PropKind> = Vec::new();
    for prop in &file.prop {
        let own = kinds.len();
        for look in std::iter::once(None).chain(prop.looks.iter().map(Some)) {
            let key = match look {
                Some(look) => format!("{look}_{}", prop.key),
                None => prop.key.clone(),
            };
            if key.is_empty() || kind_named(&kinds, &key).is_some() {
                let problem = format!("its name {key:?} is empty or another's");
                return Err(wrong(PROPS, &prop.key, problem));
            }
            let mut far: Vec<(String, f32)> = (prop.far.iter())
                .map(|far| (far.model.clone(), far.below.max(0.0)))
                .collect();
            far.sort_by(|a, b| a.1.total_cmp(&b.1));
            let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
            kinds.push(PropKind {
                key,
                own,
                model: prop.model.clone(),
                look: look.cloned(),
                far,
                size: prop.size.max(0.0),
                sink: finite(prop.sink).max(0.0),
                shadow: prop.shadow.max(0.0),
                always_drawn: prop.always_drawn,
                faces_road: prop.faces_road,
                sway: finite(prop.sway).clamp(0.0, 1.0),
                blades: prop.blades,
            });
        }
    }
    Ok(kinds)
}

impl SurfaceEntry {
    fn resolved(&self, land: usize, pattern: u32) -> Result<Surface, String> {
        let terrains = (self.terrain.iter()).map(|name| terrain_named(name));
        Ok(Surface {
            land,
            color: self.color.clone(),
            normal: self.normal.clone(),
            size: self.size.max(0.01),
            terrains: terrains.collect::<Result<Vec<Terrain>, String>>()?,
            cover: self.cover.clamp(0.0, 1.0),
            patch: self.patch.max(0.25),
            edge: self.edge.clamp(0.0, 1.0),
            pattern,
            saturation: self.saturation.max(0.0),
            tint: self.tint.map(|c| c.max(0.0)),
            depth: self.depth.max(0.0),
            turn: self.turn.clamp(0.0, 1.0),
            glow: self.glow.max(0.0),
            drift: self.drift.clamp(0.0, 1.0),
            mist: self.mist.clamp(0.0, 1.0),
            grain: self.grain.clamp(0.0, 1.0),
        })
    }
}

impl RuleEntry {
    fn resolved(&self, land: usize, kinds: &[PropKind]) -> Result<Rule, String> {
        if self.kinds.is_empty() {
            return Err(format!("what grows in {:?} names no kinds", self.places));
        }
        let of_props = (self.kinds.iter()).map(|name| {
            kind_named(kinds, name).ok_or_else(|| {
                format!(
                    "in {:?} grows {name:?}, which {PROPS} does not have",
                    self.places
                )
            })
        });
        Ok(Rule {
            terrain: terrain_named(&self.terrain)?,
            land,
            places: seed_of(&self.places),
            kinds: of_props.collect::<Result<Vec<usize>, String>>()?,
            chance: self.chance.clamp(0.0, 1.0),
            per_tile: self.per_tile.clamp(1, MAX_PER_TILE),
            even: self.even,
            spread: self.spread.clamp(0.0, 0.5),
            stray: self.stray.clamp(0.0, 0.5),
            size: self.size,
            stretch: self.stretch,
            tint: self.tint,
            color: self.color.map(|c| c.max(0.0)),
            snow: self.snow.clamp(0.0, 1.0),
            snow_depth: self.snow_depth.map(|depth| depth.clamp(0.0, 1.0)),
            cover: self.cover.clamp(0.0, 1.0),
            patch: self.patch.max(0.25),
            edge: self.edge.clamp(0.0, 1.0),
        })
    }
}

/// A seed told by a name (FNV-1a).
fn seed_of(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5, |hash, byte| {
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::data;
    use super::*;

    use crate::engine::model::fbx::{self, LoadOptions};
    use crate::game::world::scenery::mean_color;

    const LANDS_SAMPLE: &str = r#"
brightness = 1.5

[[land]]
key = "green"
name = "Green"
uk = "Зелена"
letter = "g"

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

[[land]]
key = "snow"
name = "Snow"
uk = "Сніг"
letter = "s"

[[land.ground]]
color = "snow_color.webp"
normal = "snow_normal.webp"
size = 1.0
mist = 3.0

[[land.grows]]
places = "trees"
kinds = ["bare_oak", "house"]
terrain = "Village"
chance = 1.0

[land.snowstorms]
radius = [4, 7]
seconds = [16, 26]
calm = [25, 60]
flakes = 50
"#;

    const PROPS_SAMPLE: &str = r#"
[[prop]]
key = "oak"
model = "models/oak.fbx"
looks = ["bare"]
far = [{ model = "oak_far.fbx", below = 90 }, { model = "oak_dot.fbx", below = 30 }]
sway = 0.1

[[prop]]
key = "house"
model = "models/house.fbx"
always_drawn = true
faces_road = true
"#;

    #[test]
    fn lands_and_props_are_read() {
        let landscape = data::landscape(LANDS_SAMPLE, PROPS_SAMPLE).unwrap();
        let lands: Vec<(&str, char)> = (landscape.lands.iter())
            .map(|land| (land.key, land.letter))
            .collect();
        assert_eq!(lands, [("green", 'g'), ("snow", 's')]);
        let kinds: Vec<&str> = (landscape.kinds.iter().map(|kind| kind.key.as_str())).collect();
        assert_eq!(kinds, ["oak", "bare_oak", "house"]);
        assert_eq!(landscape.kinds[1].look.as_deref(), Some("bare"));
        assert_eq!(
            (landscape.kinds[0].sway, landscape.kinds[0].sink),
            (0.1, 0.0)
        );
        assert!(landscape.kinds[2].always_drawn && landscape.kinds[2].faces_road);
        // Simpler models are listed in any order, kept the farthest first.
        let far = [("oak_dot.fbx".into(), 30.0), ("oak_far.fbx".into(), 90.0)];
        assert_eq!(landscape.kinds[1].far, far);

        let ground = &landscape.ground;
        assert_eq!((ground.brightness, ground.relief), (1.5, 1.0));
        let of_lands: Vec<usize> = (ground.surfaces.iter().map(|surface| surface.land)).collect();
        assert_eq!(of_lands, [0, 0, 1]);
        let [grass, soil, snow] = &ground.surfaces[..] else {
            panic!("three surfaces")
        };
        assert_eq!(grass.terrains, [Terrain::Plains, Terrain::Village]);
        assert_eq!(soil.terrains, [Terrain::Plains]);
        assert_eq!((grass.cover, grass.patch), (1.0, default_patch()));
        assert_eq!((soil.cover, soil.patch), (0.3, 2.0));
        assert_ne!(grass.pattern, soil.pattern);
        assert_eq!((snow.mist, snow.turn, snow.drift), (1.0, 1.0, 0.0));

        let [green, snowy] = &landscape.rules[..] else {
            panic!("two rules")
        };
        assert_eq!((green.land, green.terrain), (0, Terrain::Plains));
        assert_eq!((snowy.land, snowy.terrain), (1, Terrain::Village));
        assert_eq!(
            (&green.kinds[..], &snowy.kinds[..]),
            (&[0][..], &[1, 2][..])
        );
        assert_eq!(green.places, snowy.places, "places of one name are shared");
        assert_eq!(data::landscape("", "").unwrap().lands, []);
    }

    /// A mistake names its file, the entry it is in and what is wrong there.
    #[test]
    fn mistakes_in_the_lands_and_the_props_are_told() {
        for (from, to, told) in [
            (
                "letter = \"s\"",
                "letter = \"g\"",
                "lands.toml, \"snow\": \"green\" has the letter 'g'",
            ),
            ("key = \"snow\"", "key = \"green\"", "lands.toml, \"green\""),
            (
                "[\"oak\"]",
                "[\"ghost\"]",
                "\"ghost\", which props.toml does not have",
            ),
            ("[\"oak\"]", "[]", "names no kinds"),
            (
                "\"Village\"",
                "\"lava\"",
                "lands.toml, \"snow\": unknown terrain",
            ),
            ("mist = 3.0", "fog = 3.0", "fog"),
        ] {
            assert!(LANDS_SAMPLE.contains(from), "{from}");
            let text = LANDS_SAMPLE.replacen(from, to, 1);
            let problem = data::landscape(&text, PROPS_SAMPLE)
                .unwrap_err()
                .to_string();
            assert!(problem.contains(told), "{to}: {problem}");
        }
        // No two props, looks included, of one name.
        let twins = PROPS_SAMPLE.replace("key = \"house\"", "key = \"bare_oak\"");
        let problem = data::landscape("", &twins).unwrap_err().to_string();
        assert!(problem.contains("props.toml, \"bare_oak\""), "{problem}");
        // No more surfaces than the ground is drawn with.
        let surface = "[[land.ground]]\ncolor = \"c\"\nnormal = \"n\"\nsize = 1\n";
        let many = format!("{LANDS_SAMPLE}{}", surface.repeat(MAX_GROUND_LAYERS - 2));
        let problem = data::landscape(&many, PROPS_SAMPLE)
            .unwrap_err()
            .to_string();
        assert!(problem.contains("at most 8"), "{problem}");
    }

    #[test]
    fn a_land_says_where_and_how_often_snowstorms_blow() {
        let storms =
            |text: &str| data::landscape(text, PROPS_SAMPLE).map(|landscape| landscape.snowstorms);
        let rules = storms(LANDS_SAMPLE).unwrap().unwrap();
        assert_eq!((rules.land, rules.radius), (1, [4.0, 7.0]));
        let start = LANDS_SAMPLE.find("[land.snowstorms]").unwrap();
        assert_eq!(storms(&LANDS_SAMPLE[..start]).unwrap(), None);
        // What cannot be is told, not drawn.
        for (from, to) in [
            ("[4, 7]", "[7, 4]"),
            ("[4, 7]", "[0, 7]"),
            ("[25, 60]", "[-5, 60]"),
            ("[16, 26]", "[16, inf]"),
            ("flakes = 50", "flakes = -1"),
            ("flakes = 50", "flakes = nan"),
        ] {
            let problem = storms(&LANDS_SAMPLE.replace(from, to))
                .unwrap_err()
                .to_string();
            assert!(problem.contains("snowstorms"), "{to}: {problem}");
        }
        let shipped = data::get().landscape.snowstorms.as_ref().unwrap();
        assert_eq!(data::get().landscape.lands[shipped.land].key, "snow");
    }

    /// Every model the shipped props name loads, with its colors: in the game a broken one
    /// is only a line in the log and a thing missing from the map.
    #[test]
    fn every_model_of_the_props_loads() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let landscape = &data::get().landscape;
        assert!(!landscape.kinds.is_empty());
        for kind in &landscape.kinds {
            let options = LoadOptions {
                look: kind.look.as_deref(),
                ..LoadOptions::default()
            };
            for file in std::iter::once(&kind.model).chain(kind.far.iter().map(|(file, _)| file)) {
                match fbx::load_with(&assets.join(file), options) {
                    Ok(model) => assert!(
                        model.parts().iter().all(|part| part.texture.is_some()),
                        "{file} has no colors"
                    ),
                    Err(error) => panic!("{file}: {error}"),
                }
            }
        }
    }

    /// What was alive does not grow on where the undead or the legions rule: other models, long
    /// dead, stand in its places, so a captured tile turns its plants into them.
    #[test]
    fn living_plants_give_way_to_dead_ones() {
        let landscape = &data::get().landscape;
        let rules_of = |key: &str| {
            let land = (landscape.lands.iter().position(|land| land.key == key)).unwrap();
            (landscape.rules.iter()).filter(move |rule| rule.land == land)
        };
        let alive = |rule: &&Rule| {
            let model = |kind: &usize| landscape.kinds[*kind].model.starts_with("models/plants/");
            rule.kinds.iter().any(model)
        };
        for dead in ["dead", "burning"] {
            assert_eq!(rules_of(dead).filter(alive).count(), 0, "{dead}");
            for living in rules_of("green").filter(alive) {
                let turned = rules_of(dead).any(|rule| rule.places == living.places);
                let shown = living.chance > 0.0;
                assert!(turned || !shown, "{dead}: {:?}", living.kinds);
            }
        }
    }

    /// The same rock with moss on it and bare: one shape, two pictures.
    #[test]
    fn a_kind_can_have_other_looks() {
        let props = "[[prop]]
key = \"rock\"
model = \"models/stones/rock_1.fbx\"
looks = [\"bare\"]
";
        let landscape = data::landscape("", props).unwrap();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        assert_eq!(landscape.kind_named("bare_rock"), Some(1));
        assert_eq!((landscape.kinds[0].own, landscape.kinds[1].own), (0, 0));
        let load = |look: Option<&str>| {
            let options = LoadOptions {
                look,
                ..LoadOptions::default()
            };
            fbx::load_with(&assets.join(&landscape.kinds[0].model), options).unwrap()
        };
        let [mossy, bare] = [0, 1].map(|kind| load(landscape.kinds[kind].look.as_deref()));
        assert_eq!(mossy.indices(), bare.indices());
        let [mossy, bare] = [&mossy, &bare].map(|model| mean_color(&model.textures()[0].image));
        assert!(mossy.y > 1.5 * mossy.z, "moss is green: {mossy}");
        assert!(
            bare.max_element() < 1.25 * bare.min_element(),
            "bare rock is gray: {bare}"
        );
        assert!(
            load(Some("golden")).textures().is_empty(),
            "no such picture"
        );
    }
}
