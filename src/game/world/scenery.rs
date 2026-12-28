//! The map's scenery: props (trees, rocks, buildings…) standing on its tiles, the ground
//! they stand on, and the frame around the tile under the pointer.
//!
//! What stands where is data, in the map's `scenery.toml` (see [`SceneryConfig`]):
//! - **kinds**: a 3D model each, with its size, how deep it sits in the ground, its contact
//!   shadow, and whether it is always
//!   drawn however far the camera zooms out (buildings), or turned to face a road beside
//!   it; it may have a simpler model for when the camera is far;
//! - **rules**: on which terrain a kind stands, how often, how many per tile, how big,
//!   and whether in patches (a share of the terrain in noise-shaped patches: forests
//!   with clearings); a hash of each tile's position decides the rest, so a map always
//!   looks the same. A rule may name the land its props grow on: they and their shadows
//!   come and go with it as tiles change hands;
//! - **ground**: optional surfaces (grass, snow, crust, mud…) with real depth for the ground,
//!   each on its terrains in patches of a given share and size, lit by the sun, and the lands
//!   sharing out the map (see [`LandMap`]), each with surfaces of its own. Converting
//!   tiles to another land ([`Scenery::convert_land`]) repaints the ground around
//!   them, the change spreading out from its middle;
//! - **heights**: optional relief, hills raised from a landscape height map (see
//!   [`Relief`]); the ground, the props and the figures stand on it;
//! - **figures**: animated figures (see `super::figure`) standing on given tiles.
//!
//! A map without the file, or with empty lists, shows just its painted ground.
//!
//! Scale: model meters become tiles at [`METERS_PER_TILE`], and every kind has a size of
//! its own on top (maps show buildings and crags larger than life).
//!
//! The ground is a grid over the map: its surfaces where the map has
//! them, otherwise its painted terrain shown unlit (its light is painted in), either way
//! with soft contact shadows baked under the props, away from the sun. All of it is drawn
//! instanced by the 3D layer; copies off screen are skipped each frame, and as
//! the camera zooms out the ordinary props thin out (always the same ones, so nothing
//! flickers).

use std::collections::BTreeMap;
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
    GroundDetail, GroundLayer, GroundRing, GroundSquare, MAX_GROUND_LAYERS, ModelId, PropInstance,
    SceneCamera, SceneFrame, SceneRenderer, SceneView,
};
use crate::engine::scene::iso_camera::IsoCamera;

/// Model meters per map tile.
pub(crate) const METERS_PER_TILE: f32 = 6.0;
/// World units over which the map fades to black at its edges.
const EDGE_FADE: f32 = 3.0;
/// Most props one rule stands on a tile.
const MAX_PER_TILE: usize = 25;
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
/// Zoom (screen pixels per world unit) from which every prop is drawn, and the share
/// still drawn at [`THIN_ZOOM_FAR`] and below.
const FULL_ZOOM: f32 = 38.0;
const THIN_ZOOM_FAR: f32 = 22.0;
const THIN_SHARE: f32 = 0.4;
/// The share of its own land a plant needs in the ground under it.
const GROWING_SHARE: f32 = 0.6;
/// The hovered tile's frame: width (tiles), height above the ground.
const OUTLINE_WIDTH: f32 = 0.05;
const OUTLINE_LIFT: f32 = 0.03;
/// The picture of the whole map (see [`Scenery::picture`]): texels a side of each tile
/// (they divide [`WEIGHT_TEXELS`]), how bright its colors are, and where its light comes
/// from (the map's north-west), so that the relief shows.
const PICTURE_TEXELS: usize = 4;
const PICTURE_LIGHT: f32 = 2.2;
const PICTURE_SUN: Vec3 = Vec3::new(-0.55, 0.75, -0.35);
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
    #[serde(default)]
    merchants: Vec<MerchantFile>,
    #[serde(default)]
    towers: Vec<TowerFile>,
    #[serde(default)]
    camps: Vec<CampFile>,
    #[serde(default)]
    training_camps: Vec<TrainingCampFile>,
    #[serde(default)]
    markets: Vec<MarketFile>,
    #[serde(default)]
    ruins: Vec<RuinFile>,
}

/// Ruins: their tile, the gold and the items inside (by name, see `super::items`) and
/// the squad guarding them, places as in a squad.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuinFile {
    at: [usize; 2],
    #[serde(default)]
    gold: u32,
    #[serde(default)]
    items: Vec<String>,
    #[serde(default)]
    guard: Vec<UnitFile>,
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

/// A merchant: its tile and the wares it sells, by name (see `super::items`), one of
/// each listed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MerchantFile {
    at: [usize; 2],
    #[serde(default)]
    wares: Vec<String>,
}

/// A mercenary camp: its tile and its mercenaries.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CampFile {
    at: [usize; 2],
    #[serde(default)]
    mercenaries: Vec<MercenaryFile>,
}

/// A training camp: its tile.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrainingCampFile {
    at: [usize; 2],
}

/// A resource market: its tile and what it does with each kind of mana it trades.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MarketFile {
    at: [usize; 2],
    #[serde(default)]
    mana: Vec<RateFile>,
}

/// What a market does with a kind of mana (`dawn`, `ash`): the gold the player pays for
/// a unit (`buy`, none sold when 0 or not given), the gold the player gets for a unit
/// (`sell`, none bought when 0 or not given) and the mana it has each week (`stock`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RateFile {
    kind: String,
    #[serde(default)]
    buy: u32,
    #[serde(default)]
    sell: u32,
    #[serde(default)]
    stock: u32,
}

/// A camp's mercenary: its kind by name (see `super::figure::kind_named`) and the
/// level it comes at (the first if not given).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MercenaryFile {
    kind: String,
    #[serde(default = "first_level")]
    level: u32,
}

/// A wizard's tower: its tile and the spells it sells, by name (see `super::spells`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TowerFile {
    at: [usize; 2],
    #[serde(default)]
    spells: Vec<String>,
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
    /// The player commands it (others are the rival's, or neutrals).
    #[serde(default)]
    player: bool,
    /// Nobody's: it guards its tile and never leaves it (others not the player's are the
    /// rival's, see `super::ai`).
    #[serde(default)]
    neutral: bool,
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
    /// A neutral guard (never the player's).
    pub neutral: bool,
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

/// A merchant the map places: its tile and its wares' names, as the map gives them (see
/// `super::merchants`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerchantPlacement {
    pub tile: (usize, usize),
    pub wares: Vec<String>,
}

/// A wizard's tower the map places: its tile and its spells' names, as the map gives
/// them (see `super::towers`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TowerPlacement {
    pub tile: (usize, usize),
    pub spells: Vec<String>,
}

/// A mercenary camp the map places: its tile and its mercenaries, as the map gives
/// them (see `super::camps`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampPlacement {
    pub tile: (usize, usize),
    pub mercenaries: Vec<MercenaryPlacement>,
}

/// A resource market the map places: its tile and its rates, as the map gives them
/// (see `super::markets`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketPlacement {
    pub tile: (usize, usize),
    pub rates: Vec<RatePlacement>,
}

/// Ruins the map places: their tile, the gold and the items' names inside and the units
/// guarding them, as the map gives them (see `super::ruins`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuinPlacement {
    pub tile: (usize, usize),
    pub gold: u32,
    pub items: Vec<String>,
    pub guard: Vec<UnitPlacement>,
}

/// A market's rate for a kind of mana as the map names it: the kind's key, the gold a
/// unit costs and brings, and the weekly stock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatePlacement {
    pub kind: String,
    pub buy: u32,
    pub sell: u32,
    pub stock: u32,
}

/// A camp's mercenary as the map names it: its kind and level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MercenaryPlacement {
    pub kind: String,
    pub level: u32,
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
    /// Two textures that sharpen the layers from close by (see their `blades` and
    /// `grain`): blades of grass, and the grain of soil and stone.
    #[serde(default)]
    fine: Option<[String; 2]>,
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
    /// Tiles one repeat of the fine blades covers on its grass (0: none), and how strongly
    /// (0..1) the fine grain shows on the rest of it.
    #[serde(default)]
    blades: f32,
    #[serde(default)]
    grain: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KindFile {
    name: String,
    /// An FBX model, relative to the assets directory.
    model: String,
    /// Simpler ones drawn in its place as the camera draws back.
    #[serde(default)]
    far: Vec<FarFile>,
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
struct FarFile {
    model: String,
    /// Drawn while the zoom (screen pixels per tile) is below this.
    below: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    /// A terrain name: "plains", "forest", "hills", "mountains", …
    terrain: String,
    /// The land (1: the first) its props grow on: they come and go as tiles change hands
    /// (none: every land), their contact shadows with them.
    land: Option<usize>,
    /// Kind names, one picked per prop.
    kinds: Vec<String>,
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
    /// Scale range on top of the kind's size.
    #[serde(default = "one_range")]
    size: [f32; 2],
    /// Height range relative to the width (crags taller than wide).
    #[serde(default = "one_range")]
    stretch: [f32; 2],
    /// Brightness range.
    #[serde(default = "one_range")]
    tint: [f32; 2],
    /// Multiplies the models' colors (linear red, green, blue), to match the ground they
    /// grow on.
    #[serde(default = "white")]
    color: [f32; 3],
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

/// A kind of prop: its model and how it stands and is drawn.
#[derive(Debug, Clone, PartialEq)]
struct PropKind {
    /// Its FBX model, relative to the assets directory.
    model: String,
    /// See [`KindFile::far`]: its simpler models, each with the zoom below which it is
    /// drawn, the farthest first.
    far: Vec<(String, f32)>,
    size: f32,
    /// See [`KindFile::sink`].
    sink: f32,
    shadow: f32,
    always_drawn: bool,
    faces_road: bool,
    /// See [`KindFile::sway`] and [`KindFile::blades`].
    sway: f32,
    blades: bool,
}

/// A placement rule (see [`RuleFile`]), with names resolved.
#[derive(Debug, Clone, PartialEq)]
struct Rule {
    terrain: Terrain,
    /// 0-based (see [`RuleFile::land`]).
    land: Option<usize>,
    kinds: Vec<usize>,
    chance: f32,
    per_tile: usize,
    even: bool,
    spread: f32,
    size: [f32; 2],
    stretch: [f32; 2],
    tint: [f32; 2],
    color: [f32; 3],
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
    depth: f32,
    turn: f32,
    glow: f32,
    drift: f32,
    mist: f32,
    blades: f32,
    grain: f32,
}

/// The ground's surfaces (see [`GroundFile`]); at least one.
#[derive(Debug, Clone, PartialEq)]
struct GroundConfig {
    brightness: f32,
    relief: f32,
    fine: Option<[String; 2]>,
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
    merchants: Vec<MerchantPlacement>,
    towers: Vec<TowerPlacement>,
    camps: Vec<CampPlacement>,
    /// The tiles of its training camps.
    training_camps: Vec<(usize, usize)>,
    markets: Vec<MarketPlacement>,
    ruins: Vec<RuinPlacement>,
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

    /// The merchants the map places, in the file's order.
    pub fn merchants(&self) -> &[MerchantPlacement] {
        &self.merchants
    }

    /// The wizard's towers the map places, in the file's order.
    pub fn towers(&self) -> &[TowerPlacement] {
        &self.towers
    }

    /// The mercenary camps the map places, in the file's order.
    pub fn camps(&self) -> &[CampPlacement] {
        &self.camps
    }

    /// The tiles of the training camps the map places, in the file's order.
    pub fn training_camps(&self) -> &[(usize, usize)] {
        &self.training_camps
    }

    /// The resource markets the map places, in the file's order.
    pub fn markets(&self) -> &[MarketPlacement] {
        &self.markets
    }

    /// The ruins the map places, in the file's order.
    pub fn ruins(&self) -> &[RuinPlacement] {
        &self.ruins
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
            .map(|kind| PropKind {
                model: kind.model.clone(),
                far: {
                    let mut far: Vec<(String, f32)> = (kind.far.iter())
                        .map(|far| (far.model.clone(), far.below.max(0.0)))
                        .collect();
                    far.sort_by(|a, b| a.1.total_cmp(&b.1));
                    far
                },
                size: kind.size.max(0.0),
                sink: if kind.sink.is_finite() {
                    kind.sink.max(0.0)
                } else {
                    0.0
                },
                shadow: kind.shadow.max(0.0),
                always_drawn: kind.always_drawn,
                faces_road: kind.faces_road,
                sway: if kind.sway.is_finite() {
                    kind.sway.clamp(0.0, 1.0)
                } else {
                    0.0
                },
                blades: kind.blades,
            })
            .collect();
        let kind_named = |name: &str| {
            file.kinds
                .iter()
                .position(|kind| kind.name == name)
                .ok_or_else(|| format!("unknown kind {name:?}"))
        };
        let lands = file
            .ground
            .as_ref()
            .map_or(0, |ground| ground.lands.len().max(1));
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
                if let Some(land) = rule.land.filter(|land| !(1..=lands).contains(land)) {
                    return Err(format!(
                        "a rule for {:?} names land {land} of {lands}",
                        rule.terrain
                    ));
                }
                Ok(Rule {
                    terrain,
                    land: rule.land.map(|land| land - 1),
                    kinds: kind_indices,
                    chance: rule.chance.clamp(0.0, 1.0),
                    per_tile: rule.per_tile.clamp(1, MAX_PER_TILE),
                    even: rule.even,
                    spread: rule.spread.clamp(0.0, 0.5),
                    size: rule.size,
                    stretch: rule.stretch,
                    tint: rule.tint,
                    color: rule.color.map(|c| c.max(0.0)),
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
                    land: None,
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
                            depth: layer.depth.max(0.0),
                            turn: layer.turn.clamp(0.0, 1.0),
                            glow: layer.glow.max(0.0),
                            drift: layer.drift.clamp(0.0, 1.0),
                            mist: layer.mist.clamp(0.0, 1.0),
                            blades: layer.blades.max(0.0),
                            grain: layer.grain.clamp(0.0, 1.0),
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
                    fine: ground.fine,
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
                neutral: figure.neutral && !figure.player,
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
        let merchants = file
            .merchants
            .iter()
            .map(|merchant| MerchantPlacement {
                tile: (merchant.at[0], merchant.at[1]),
                wares: merchant.wares.clone(),
            })
            .collect();
        let towers = file
            .towers
            .iter()
            .map(|tower| TowerPlacement {
                tile: (tower.at[0], tower.at[1]),
                spells: tower.spells.clone(),
            })
            .collect();
        let camps = file
            .camps
            .iter()
            .map(|camp| CampPlacement {
                tile: (camp.at[0], camp.at[1]),
                mercenaries: camp
                    .mercenaries
                    .iter()
                    .map(|mercenary| MercenaryPlacement {
                        kind: mercenary.kind.clone(),
                        level: mercenary.level,
                    })
                    .collect(),
            })
            .collect();
        let training_camps = file
            .training_camps
            .iter()
            .map(|camp| (camp.at[0], camp.at[1]))
            .collect();
        let markets = file
            .markets
            .iter()
            .map(|market| MarketPlacement {
                tile: (market.at[0], market.at[1]),
                rates: market
                    .mana
                    .iter()
                    .map(|rate| RatePlacement {
                        kind: rate.kind.clone(),
                        buy: rate.buy,
                        sell: rate.sell,
                        stock: rate.stock,
                    })
                    .collect(),
            })
            .collect();
        let ruins = file
            .ruins
            .iter()
            .map(|ruin| RuinPlacement {
                tile: (ruin.at[0], ruin.at[1]),
                gold: ruin.gold,
                items: ruin.items.clone(),
                guard: units(&ruin.guard),
            })
            .collect();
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
            merchants,
            towers,
            camps,
            training_camps,
            markets,
            ruins,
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
    /// The land it grows on (see [`RuleFile::land`]); `None`: any.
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
        let clamp = |value: f32, most: usize| value.clamp(0.0, most as f32) as usize;
        TileRect {
            x0: clamp((center.x - reach).floor(), width),
            y0: clamp((center.y - reach).floor(), height),
            x1: clamp((center.x + reach).ceil(), width),
            y1: clamp((center.y + reach).ceil(), height),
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
    /// The land it grows on (see [`RuleFile::land`]); `None`: any.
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
    /// See [`PropKind::far`].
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

/// Whether something that grows on `land` finds enough of it at map point `at`: most of
/// the ground there, as it shows (its borders stray off the tiles).
fn grows_at(lands: Option<&LandMap>, land: Option<usize>, at: Vec2) -> bool {
    let (Some(land), Some(lands)) = (land, lands) else {
        return true;
    };
    let mut shares = [0.0; MAX_LANDS];
    lands.shares(at, &mut shares);
    shares
        .get(land)
        .is_some_and(|share| *share >= GROWING_SHARE)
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
    /// Whether the ground has its surfaces (then it draws the hovered tile's frame
    /// itself, following the relief).
    detailed: bool,
    outline: Option<ModelId>,
    map_size: Vec2,
    relief: Relief,
    /// The painted terrain, small: [`Self::picture`]'s size.
    painted: RgbaImage,
    /// Seconds the wind has blown, starting over every [`WIND_CYCLE`].
    wind_time: f32,
}

impl Scenery {
    /// Places `config`'s props on `map` (keeping `reserved` tiles clear for figures),
    /// loads and uploads their models, and lays the ground under them: `config`'s
    /// surfaces, over `ground` (the painted terrain covering the whole map) where they
    /// leave it bare.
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
        let land_map = config.ground.as_ref().map(|ground_config| {
            LandMap::from_points(
                map.width(),
                map.height(),
                &ground_config.lands,
                ground_config.border,
            )
        });

        // Models that share textures decode each once.
        let cache = TextureCache::default();
        let options = LoadOptions {
            cache: Some(&cache),
            ..LoadOptions::default()
        };
        let mut uploaded: Vec<ModelId> = Vec::new();
        let mut load =
            |file: &str, blades: bool| match fbx::load_with(&assets_dir.join(file), options) {
                Ok(model) => {
                    let id = if blades {
                        scene.create_plant_model(device, queue, &model)
                    } else {
                        scene.create_static_model(device, queue, &model)
                    };
                    uploaded.push(id);
                    Some((model, id))
                }
                Err(error) => {
                    tracing::error!("scenery model missing: {error}");
                    None
                }
            };

        let mut batches: Vec<Batch> = Vec::new();
        for (kind, config) in kinds.iter().enumerate() {
            if !placements.iter().any(|placement| placement.kind == kind) {
                continue;
            }
            let Some((model, id)) = load(&config.model, config.blades) else {
                continue;
            };
            let far = config
                .far
                .iter()
                .filter_map(|(file, below)| load(file, config.blades).map(|(_, id)| (id, *below)))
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
                        let instance = PropInstance::new(world_from_model, [r, g, b, 0.0]).swaying(
                            reach,
                            wind_phase(placement.position),
                            top,
                        );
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

        // The painted ground keeps the shadows of what never moves; its surfaces, whose
        // shade follows the lands, those of all that stands.
        let props = || batches.iter().flat_map(|batch| &batch.props);
        let lasting: Vec<Shadow> = (props().filter(|prop| prop.land.is_none()))
            .map(|prop| prop.shadow)
            .collect();
        let texels = ground.width as f32 / map_size.x.max(1.0);
        bake_shadows(&mut ground, texels, &lasting);
        let painted = shrunk(
            &ground,
            map.width() * PICTURE_TEXELS,
            map.height() * PICTURE_TEXELS,
        );
        // The ground's surfaces, following the lands.
        let mut weights = None;
        let mut shade = None;
        if let (Some(ground_config), Some(land_map)) = (&config.ground, &land_map) {
            let standing: Vec<Shadow> = (props().filter(|prop| prop.stands))
                .map(|prop| prop.shadow)
                .collect();
            let cast = Shade::new(ground.width, ground.height, map_size, &standing);
            let mut built = GroundWeights::new(map, ground_config, land_map);
            if let Some(colors) = set_ground_surfaces(
                ground_config,
                &built.images,
                &cast.image,
                assets_dir,
                device,
                queue,
                scene,
            ) {
                built.colors = colors;
                weights = Some(built);
                shade = Some(cast);
            }
        }
        let detailed = weights.is_some();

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
            detailed,
            outline,
            map_size,
            relief,
            painted,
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

    /// Sets the frame's view and light for `camera` and queues the ground, the frame
    /// around `hovered` in its color (linear), `ring` (the ground with surfaces paints
    /// it) and the props on screen.
    pub fn draw(
        &self,
        camera: &IsoCamera,
        hovered: Option<((usize, usize), [f32; 3])>,
        ring: Option<GroundRing>,
        frame: &mut SceneFrame,
    ) {
        let seen = Self::seen_by(camera);
        let clip_from_world = seen.clip_from_world;
        // The ground with surfaces draws the hovered tile's frame over itself, flat at
        // the height of the tile's middle, as the outline model below lies.
        let square = hovered
            .filter(|_| self.detailed)
            .map(|((x, y), color)| GroundSquare {
                corner: Vec2::new(x as f32, y as f32),
                height: self.relief.height(x as f32 + 0.5, y as f32 + 0.5),
                side: 1.0,
                width: OUTLINE_WIDTH,
                color,
            });
        frame.view = SceneView {
            clip_from_world,
            light_from_world: seen.light_from_world,
            map_size: self.map_size,
            edge_fade: EDGE_FADE,
            sight_slant: seen.sight_slant,
            ground_square: square,
            ground_ring: ring.filter(|_| self.detailed),
            wind: WIND,
            wind_time: self.wind_time,
            // The screen that keeps the fog of war and the reach turns them on.
            fog: false,
            reach: false,
        };
        frame.light.direction = seen.light_direction;
        frame.light.ambient = AMBIENT;

        let unlit = [1.0, 1.0, 1.0, 1.0];
        if let Some(ground) = self.ground {
            frame.push_ground(ground, PropInstance::new(Mat4::IDENTITY, unlit));
        }
        if let (Some(outline), Some(((x, y), [r, g, b])), false) =
            (self.outline, hovered, self.detailed)
        {
            // A flat frame, at the height of the tile's middle.
            let ground = self.relief.height(x as f32 + 0.5, y as f32 + 0.5);
            let at = Mat4::from_translation(Vec3::new(x as f32, ground + OUTLINE_LIFT, y as f32));
            frame.push_props(outline, [PropInstance::new(at, [r, g, b, 1.0])]);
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
                let rows = (rule.per_tile as f32).sqrt().round().max(1.0) as u32;
                let copies = if rule.even {
                    rows * rows
                } else {
                    rule.per_tile as u32
                };
                for copy in 0..copies {
                    let n = 10 + copy * 10;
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
                    out.push(Placement {
                        kind,
                        position: middle + from_middle,
                        turn,
                        scale: Vec2::new(across, up),
                        tint: rule.color.map(|c| c * bright),
                        land: rule.land,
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
) -> Option<Vec<Vec3>> {
    let (images, fine) = match load_ground_images(config, assets_dir) {
        Ok(images) => images,
        Err(problem) => {
            tracing::error!("the ground stays painted: {problem}");
            return None;
        }
    };
    let layers: Vec<GroundLayer<'_>> = images
        .iter()
        .zip(&config.layers)
        .map(|((color, normal), layer)| GroundLayer {
            color,
            normal,
            size: layer.size,
            depth: layer.depth,
            turn: layer.turn,
            glow: layer.glow,
            drift: layer.drift,
            mist: layer.mist,
            blades: layer.blades,
            grain: layer.grain,
        })
        .collect();
    let [low, high] = weights;
    let detail = GroundDetail {
        layers: &layers,
        fine: fine.as_ref().map(|[blades, grain]| [blades, grain]),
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
            tracing::error!("the ground stays painted: {problem}");
            None
        }
    }
}

/// An sRGB image's mean color, linear; every few pixels are enough for it.
fn mean_color(image: &RgbaImage) -> Vec3 {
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

/// `image` made smaller, `width` x `height`: each pixel the mean of those it covers (of
/// one, where the image is no larger).
fn shrunk(image: &RgbaImage, width: usize, height: usize) -> RgbaImage {
    let (from_width, from_height) = (image.width as usize, image.height as usize);
    // The pixels a new one covers: at least one, all on the image.
    let covered = |at: usize, from: usize, to: usize| {
        let start = (at * from / to).min(from.saturating_sub(1));
        start..((at + 1) * from / to).clamp(start + 1, from.max(start + 1))
    };
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 4];
            let mut count = 0;
            for row in covered(y, from_height, height) {
                for column in covered(x, from_width, width) {
                    let index = (row * from_width + column) * 4;
                    for (sum, &value) in sum.iter_mut().zip(&image.pixels[index..index + 4]) {
                        *sum += u32::from(value);
                    }
                    count += 1;
                }
            }
            pixels.extend(sum.map(|sum| (sum / count) as u8));
        }
    }
    RgbaImage {
        width: width as u32,
        height: height as u32,
        pixels,
    }
}

/// A ground surface's color and normal map.
type Surface = (RgbaImage, RgbaImage);

/// Every surface's color and normal map and the fine textures, decoded side by side and
/// brought to the first color map's size (the GPU keeps them in arrays of one size).
fn load_ground_images(
    config: &GroundConfig,
    assets_dir: &Path,
) -> Result<(Vec<Surface>, Option<[RgbaImage; 2]>), String> {
    let started = std::time::Instant::now();
    let load = |path: &str| assets::load_rgba(&assets_dir.join(path)).map_err(|e| e.to_string());
    let (loaded, fine) = std::thread::scope(|scope| {
        let fine = (config.fine.as_ref())
            .map(|paths| paths.each_ref().map(|path| scope.spawn(move || load(path))));
        let workers: Vec<_> = config
            .layers
            .iter()
            .map(|layer| {
                scope.spawn(move || -> Result<Surface, String> {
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
        let fine = match fine {
            Some([blades, grain]) => Some([
                blades.join().unwrap_or_else(|_| Err(failed()))?,
                grain.join().unwrap_or_else(|_| Err(failed()))?,
            ]),
            None => None,
        };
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
        layers = config.layers.len(),
        ms = started.elapsed().as_millis(),
        "ground surfaces decoded"
    );
    let fine = fine.map(|images| images.map(|image| fit(image, width, height)));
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
    /// Each layer's mean color, linear (see [`Self::color_at`]).
    colors: Vec<Vec3>,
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
    let area = shadow.area(texels, width, height);
    for y in area.y0.max(within.y0)..area.y1.min(within.y1) {
        for x in area.x0.max(within.x0)..area.x1.min(within.x1) {
            let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(center) / reach;
            if d >= 1.0 {
                continue;
            }
            let falloff = (1.0 - d * d) * (1.0 - d * d);
            let keep = 1.0 - 0.42 * falloff;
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

/// A white square frame around one tile (0..1 on x and z).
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
            vertices.push(flat_vertex(Vec3::new(x, 0.0, z), [1.0; 3], [0.0; 2], 0.0));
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
        assert!(!config.kinds[0].always_drawn);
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
            land: None,
        };
        bake_shadows(&mut ground, 4.0, &[oak.shadow(&config.kinds)]);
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
depth = 0.2
glow = 1.5
mist = 3.0
";
        let config = SceneryConfig::parse(text).unwrap();
        let ground = config.ground.as_ref().unwrap();
        assert_eq!(ground.lands, [Vec2::new(6.0, 12.0), Vec2::new(18.0, 12.0)]);
        assert_eq!(
            (ground.layers[0].land, ground.layers[1].land),
            (Some(0), Some(1))
        );
        let last = &ground.layers[1];
        assert_eq!((last.depth, last.glow, last.mist), (0.2, 1.5, 1.0));
        let first = &ground.layers[0];
        assert_eq!((first.depth, first.turn, first.drift), (0.0, 1.0, 0.0));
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

    /// The plain map's scenery parses; what it places by hand stands on the map, clear
    /// of its edges.
    #[test]
    fn the_plain_maps_props_stand_on_the_map() {
        let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps/plain");
        let config = full_map();
        let map = TerrainMap::load(&maps.join("map.toml")).unwrap();
        let size = Vec2::new(map.width() as f32, map.height() as f32);
        assert!(!config.props.is_empty());
        for prop in &config.props {
            let inside = prop.position.min(size - prop.position);
            assert!(inside.min_element() >= PROP_EDGE_MARGIN, "{prop:?}");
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
        // Props of unknown kinds are refused, and so are kinds that are no 3D models.
        assert!(SceneryConfig::parse(&text.replace("kind = \"bush\"", "kind = \"oak\"")).is_err());
        let picture = text.replace("model = \"b.fbx\"", "sprite = \"b.webp\"");
        assert!(SceneryConfig::parse(&picture).is_err());
    }

    /// What a kind sinks grows with the copy, and is what the flat ground cuts off.
    #[test]
    fn a_kind_sinks_into_the_ground() {
        let text = "version = 1
[[kinds]]
name = \"tuft\"
model = \"t.fbx\"
size = 3.0
sink = 0.25
[[props]]
kind = \"tuft\"
at = [3.5, 4.5]
turn = 40
size = 2.0
";
        let config = SceneryConfig::parse(text).unwrap();
        let place = config.props[0].world_from_model(&config.kinds, &Relief::flat(8, 8));
        let cut = place.transform_point3(Vec3::Y * 0.25);
        assert!(cut.distance(Vec3::new(3.5, 0.0, 4.5)) < 1e-5, "{cut}");
        let foot = place.transform_point3(Vec3::ZERO);
        let expected = -0.25 * 2.0 * 3.0 / METERS_PER_TILE;
        assert!((foot.y - expected).abs() < 1e-5, "{foot}");
        // Without it a model stands on its lowest point.
        let config = SceneryConfig::parse(&text.replace("sink = 0.25\n", "")).unwrap();
        assert_eq!(config.kinds[0].sink, 0.0);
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

    /// A map of two lands side by side, meeting at x = 12, whose rule grows a bush with
    /// a contact shadow on every tile of the second.
    const TWO_LANDS: &str = r#"
version = 1
[ground]
lands = [[6.0, 12.0], [18.0, 12.0]]
border = 1.2
[[kinds]]
name = "bush"
model = "bush.fbx"
far = [{ model = "bush_far.fbx", below = 90 }, { model = "bush_dot.fbx", below = 30 }]
shadow = 0.4
[[kinds]]
name = "stone"
model = "stone.fbx"
shadow = 0.4
[[rules]]
terrain = "plains"
kinds = ["bush"]
chance = 1.0
land = 2
[[rules]]
terrain = "plains"
kinds = ["stone"]
chance = 1.0
"#;

    #[test]
    fn a_kind_may_have_a_simpler_model_for_when_the_camera_is_far() {
        let config = SceneryConfig::parse(TWO_LANDS).unwrap();
        // Listed in any order, kept the farthest first.
        let levels = [("bush_dot.fbx".into(), 30.0), ("bush_far.fbx".into(), 90.0)];
        assert_eq!(config.kinds[0].far, levels);
        assert!(config.kinds[1].far.is_empty());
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

    #[test]
    fn a_rule_names_a_land_the_map_has() {
        let config = SceneryConfig::parse(TWO_LANDS).unwrap();
        assert_eq!(config.rules[0].land, Some(1));
        assert_eq!(config.rules[1].land, None);
        for wrong in ["land = 0", "land = 3"] {
            let text = TWO_LANDS.replace("land = 2", wrong);
            assert!(SceneryConfig::parse(&text).is_err(), "{wrong}");
        }
    }

    /// Plants stand on their own land only, and when tiles change hands they come and go
    /// as the front reaches them, not before.
    #[test]
    fn plants_come_and_go_with_their_land() {
        let config = SceneryConfig::parse(TWO_LANDS).unwrap();
        let map = TerrainMap::from_rows(&vec!["........................"; 24]);
        let ground = LandMap::from_points(
            map.width(),
            map.height(),
            &[Vec2::new(6.0, 12.0), Vec2::new(18.0, 12.0)],
            1.2,
        );
        let placements = place(&map, &[], &config.rules, &config.kinds);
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
                    shadow: placement.shadow(&config.kinds),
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
            detailed: false,
            outline: None,
            map_size: Vec2::splat(24.0),
            relief: Relief::flat(24, 24),
            painted: RgbaImage::solid(1, 1, [0; 4]),
            wind_time: 0.0,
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
        let map = TerrainMap::from_rows(&["....", "...."]);
        let text = TWO_LANDS.replace(
            "land = 2",
            "land = 2\ntint = [0.5, 0.5]\ncolor = [1.0, 0.5, 2.0]",
        );
        let config = SceneryConfig::parse(&text).unwrap();
        let placed = place(&map, &[], &config.rules, &config.kinds);
        assert!(!placed.is_empty());
        for placement in placed {
            let expected = match placement.kind {
                0 => [0.5, 0.25, 1.0],
                _ => [1.0; 3],
            };
            assert_eq!(placement.tint, expected);
        }
    }

    /// A lawn: every tile has its square number of tufts, each in its own cell.
    #[test]
    fn an_even_rule_covers_its_tiles_like_a_lawn() {
        let text = "version = 1
[[kinds]]
name = \"tuft\"
model = \"t.fbx\"
sway = 0.5
blades = true
[[rules]]
terrain = \"plains\"
kinds = [\"tuft\"]
chance = 1.0
per_tile = 10
even = true
spread = 0.5
";
        let config = SceneryConfig::parse(text).unwrap();
        assert!(config.kinds[0].blades);
        let map = TerrainMap::from_rows(&["....", "....", "...."]);
        let placements = place(&map, &[], &config.rules, &config.kinds);
        assert_eq!(placements.len(), 4 * 3 * 9);
        let cells: std::collections::HashSet<(i32, i32)> = placements
            .iter()
            .map(|placement| (placement.position * 3.0).floor().as_ivec2().into())
            .collect();
        assert_eq!(cells.len(), placements.len());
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
    fn figures_are_listed_with_their_tiles() {
        let text = "version = 1
[[figures]]
kind = \"paladin\"
at = [24, 24]
player = true
[[figures]]
kind = \"dragon\"
at = [28, 25]
[[figures]]
kind = \"knight\"
at = [20, 25]
neutral = true
";
        let config = SceneryConfig::parse(text).unwrap();
        let placed: Vec<(&str, (usize, usize), bool, bool)> = config
            .figures()
            .iter()
            .map(|figure| {
                (
                    figure.kind.as_str(),
                    figure.tile,
                    figure.player,
                    figure.neutral,
                )
            })
            .collect();
        assert_eq!(
            placed,
            [
                ("paladin", (24, 24), true, false),
                ("dragon", (28, 25), false, false),
                ("knight", (20, 25), false, true)
            ]
        );
        assert!(
            SceneryConfig::parse("version = 1")
                .unwrap()
                .figures()
                .is_empty()
        );
        assert!(SceneryConfig::parse("version = 1\n[[figures]]\nkind = \"hero\"").is_err());
    }

    /// The shipped map's ground and relief with a full map's places and figures on it
    /// (tests/data/plain_places.toml: what stood there until it was cleared).
    fn full_map() -> SceneryConfig {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        let text = read("assets/maps/plain/scenery.toml") + &read("tests/data/plain_places.toml");
        SceneryConfig::parse(&text).unwrap()
    }

    /// The shipped map as the game walks it: its relief's mountains closed.
    fn shipped_ground(config: &SceneryConfig) -> TerrainMap {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut map = TerrainMap::load(&assets.join("maps/plain/map.toml")).unwrap();
        let relief = build_relief(config.heights.as_ref(), &map, &assets);
        assert!(relief.is_flat(), "the plain map has no mountains");
        map.raise_mountains(|x, y| relief.is_mountain(x, y));
        map
    }

    /// The plain map is flat and all of it is open: the hero can walk to every place and
    /// figure of a full map, and to every tile.
    #[test]
    fn the_shipped_map_is_flat_and_open_all_over() {
        let full = full_map();
        let map = shipped_ground(&full);
        let hero = full.figures().iter().find(|f| f.player).unwrap().tile;
        let ways =
            super::super::path::PathMap::new(&map, hero, |_| super::super::path::Passage::Open);
        let places = (full.figures().iter().map(|figure| figure.tile))
            .chain(full.capital().map(|capital| capital.tile))
            .chain(full.sites().iter().map(|site| site.tile))
            .chain(full.cities().iter().map(|city| city.tile))
            .chain(full.treasures().iter().map(|treasure| treasure.tile))
            .chain(full.merchants().iter().map(|merchant| merchant.tile))
            .chain(full.towers().iter().map(|tower| tower.tile))
            .chain(full.camps().iter().map(|camp| camp.tile))
            .chain(full.training_camps().iter().copied())
            .chain(full.markets().iter().map(|market| market.tile))
            .chain(full.ruins().iter().map(|ruin| ruin.tile));
        for tile in places {
            assert!(ways.to(tile).is_some(), "{tile:?} is out of reach");
        }
        for (x, y) in (0..map.height()).flat_map(|y| (0..map.width()).map(move |x| (x, y))) {
            assert!(ways.to((x, y)).is_some(), "({x}, {y}) is cut off");
        }
    }

    /// Draws the plain map's ground to pictures, for judging its look and its cost
    /// without the game's window; needs a GPU, so it runs only when asked for:
    /// `GROUND_SHOTS="start,24,24,42" cargo test --release ground_to_pictures -- --ignored
    /// --nocapture`. Each shot is `name,x,y,zoom[,yaw degrees[,seconds]]` (the wind's
    /// clock), split by `;`; the pictures go to `GROUND_OUT` (the temporary folder
    /// without it), `GROUND_WIDTH` pixels wide with `GROUND_SAMPLES` samples each (1920 and
    /// 4 without them). With `GROUND_MOVES` set it also times the view zooming in and out
    /// by a few notches of the wheel, turning and panning from there, and draws frames of
    /// each as it moves (`<name>_<movement><frame>`).
    #[test]
    #[ignore = "draws pictures on the GPU"]
    fn ground_to_pictures() {
        let number = |name: &str, or: u32| {
            std::env::var(name).map_or(or, |value| value.parse::<u32>().unwrap())
        };
        let width = number("GROUND_WIDTH", 1920);
        let size = [width, width * 9 / 16];
        let samples = number("GROUND_SAMPLES", 4);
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
            samples,
        );
        scene.ensure_target(&device, size);
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let map = TerrainMap::load(&assets.join("maps/plain/map.toml")).unwrap();
        // GROUND_SCENERY: another scenery file to draw (its models relative to the assets).
        let scenery = std::env::var_os("GROUND_SCENERY").map_or_else(
            || assets.join("maps/plain/scenery.toml"),
            std::path::PathBuf::from,
        );
        let config = SceneryConfig::load(&scenery);
        // As fine as the shipped map's painting: the shadows are baked as finely.
        let paint = RgbaImage::solid(1536, 1536, [90, 90, 90, 255]);
        let mut scenery = Scenery::new(
            &map,
            &config,
            &[],
            paint,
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
            let map_size = Vec2::new(map.width() as f32, map.height() as f32);
            let viewport = Vec2::new(size[0] as f32, size[1] as f32);
            let mut camera = IsoCamera::new(map_size, viewport, at(2, 42.0), 5.0, 768.0);
            camera.set_yaw(camera.yaw() + at(3, 0.0).to_radians());
            camera.look_at(Vec2::new(at(0, 24.0), at(1, 24.0)));
            scenery.wind_time = at(4, 10.0);
            let mut frame = SceneFrame::default();
            scenery.draw(&camera, None, None, &mut frame);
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
                    scenery.draw(&camera, None, None, &mut frame);
                    frame.heading = (movement != "pan").then(|| Scenery::seen_by(&heading));
                    let took = render(&mut scene, &frame);
                    (total, worst) = (total + took, worst.max(took));
                    if matches!(index, 4 | 10 | 16) {
                        save(&scene, &format!("{name}_{movement}{index}"));
                    }
                }
                // At rest again, until its own sharp picture is whole.
                let mut frame = SceneFrame::default();
                scenery.draw(&camera, None, None, &mut frame);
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
        // A full map's squads all fit their leaders.
        let full = full_map();
        let mut units = 0;
        let mut items = 0;
        for figure in full.figures() {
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
        // The rival has a hero to play, and neutrals stand guard.
        let owners = |player: bool, neutral: bool| {
            full.figures()
                .iter()
                .filter(|figure| figure.player == player && figure.neutral == neutral)
                .count()
        };
        assert!(owners(false, false) > 0, "the rival's");
        assert!(owners(false, true) > 0, "neutrals");
        // Its capital stands on open ground, its garrison fits.
        let capital = full.capital().expect("a capital");
        let map = shipped_ground(&full);
        let (x, y) = capital.tile;
        assert!(super::super::path::walkable(map.get(x, y).unwrap()));
        assert!(
            full.figures()
                .iter()
                .all(|figure| figure.tile != capital.tile)
        );
        // No hero of the rival's takes it on the first day, before the player could act.
        let points = super::super::turns::MOVE_POINTS;
        for hero in full.figures().iter().filter(|f| !f.player && !f.neutral) {
            let ways = super::super::path::PathMap::new(&map, hero.tile, |_| {
                super::super::path::Passage::Open
            });
            let way = ways.to(capital.tile).expect("a way to the capital");
            let costs = super::super::path::step_costs(&map, &way);
            let turns = super::super::turns::turns_of_steps(&costs, points, points);
            assert!(turns.last() > Some(&0), "{} is too near", hero.kind);
        }
        let mut garrison = super::super::squad::Garrison::default();
        for unit in &capital.garrison {
            garrison.add_named(&unit.kind, &unit.cell, None).unwrap();
        }
        assert!(!garrison.units().is_empty());
        // Its sites are of known kinds, each on open ground of its own, away from the
        // capital; one is held by a neutral standing on it.
        let sites = full.sites();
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
            full.figures()
                .iter()
                .any(|figure| !figure.player && figure.tile == site.tile)
        }));
        // Its cities stand on open ground of their own, their garrisons fit their
        // levels' places and guard them.
        let cities = full.cities();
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
                full.figures()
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
        let treasures = full.treasures();
        let guarded = |tile: (usize, usize)| {
            full.figures()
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
                full.figures()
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
        // Its merchants stand on open ground of their own, away from every other place
        // and figure, each with known wares to sell.
        let merchants = full.merchants();
        assert!(!merchants.is_empty());
        for (index, merchant) in merchants.iter().enumerate() {
            let (x, y) = merchant.tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(merchant.tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != merchant.tile));
            assert!(cities.iter().all(|city| city.tile != merchant.tile));
            assert!(treasures.iter().all(|other| other.tile != merchant.tile));
            assert!(
                merchants[..index]
                    .iter()
                    .all(|other| other.tile != merchant.tile)
            );
            assert!(
                full.figures()
                    .iter()
                    .all(|figure| figure.tile != merchant.tile)
            );
            assert!(
                full.placed_props()
                    .filter_map(|point| map.tile_at(point.x, point.y))
                    .all(|tile| tile != merchant.tile)
            );
            assert!(!merchant.wares.is_empty());
            for item in &merchant.wares {
                assert!(super::super::items::named(item).is_some(), "{item}");
            }
        }
        // Its wizard's towers too, each with known spells, a page of them at most, a
        // neutral one among them.
        let towers = full.towers();
        assert!(!towers.is_empty());
        for (index, tower) in towers.iter().enumerate() {
            let (x, y) = tower.tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(tower.tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != tower.tile));
            assert!(cities.iter().all(|city| city.tile != tower.tile));
            assert!(treasures.iter().all(|other| other.tile != tower.tile));
            assert!(merchants.iter().all(|other| other.tile != tower.tile));
            assert!(towers[..index].iter().all(|other| other.tile != tower.tile));
            assert!(
                full.figures()
                    .iter()
                    .all(|figure| figure.tile != tower.tile)
            );
            assert!(
                full.placed_props()
                    .filter_map(|point| map.tile_at(point.x, point.y))
                    .all(|tile| tile != tower.tile)
            );
            let spells: Vec<_> = tower
                .spells
                .iter()
                .map(|key| super::super::spells::named(key).unwrap_or_else(|| panic!("{key}")))
                .collect();
            assert!((1..=super::super::towers::MOST_SPELLS).contains(&spells.len()));
            assert!(spells.iter().any(|spell| spell.mana.is_none()));
        }
        // Its mercenary camps too, each with known kinds this build has bodies for, a
        // page of them at most.
        let camps = full.camps();
        assert!(!camps.is_empty());
        for (index, camp) in camps.iter().enumerate() {
            let (x, y) = camp.tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(camp.tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != camp.tile));
            assert!(cities.iter().all(|city| city.tile != camp.tile));
            assert!(treasures.iter().all(|other| other.tile != camp.tile));
            assert!(merchants.iter().all(|other| other.tile != camp.tile));
            assert!(towers.iter().all(|other| other.tile != camp.tile));
            assert!(camps[..index].iter().all(|other| other.tile != camp.tile));
            assert!(full.figures().iter().all(|figure| figure.tile != camp.tile));
            assert!(
                full.placed_props()
                    .filter_map(|point| map.tile_at(point.x, point.y))
                    .all(|tile| tile != camp.tile)
            );
            assert!((1..=super::super::camps::MOST_MERCENARIES).contains(&camp.mercenaries.len()));
            for mercenary in &camp.mercenaries {
                let kind = super::super::figure::kind_named(&mercenary.kind)
                    .unwrap_or_else(|| panic!("{}", mercenary.kind));
                assert!(mercenary.level >= 1);
                assert!(kind.portrait.is_some(), "{}", mercenary.kind);
            }
        }
        // Its training camps too, each on a tile of its own.
        let training = full.training_camps();
        assert!(!training.is_empty());
        for (index, &tile) in training.iter().enumerate() {
            let (x, y) = tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != tile));
            assert!(cities.iter().all(|city| city.tile != tile));
            assert!(treasures.iter().all(|other| other.tile != tile));
            assert!(merchants.iter().all(|other| other.tile != tile));
            assert!(towers.iter().all(|other| other.tile != tile));
            assert!(camps.iter().all(|other| other.tile != tile));
            assert!(!training[..index].contains(&tile));
            assert!(full.figures().iter().all(|figure| figure.tile != tile));
            assert!(
                full.placed_props()
                    .filter_map(|point| map.tile_at(point.x, point.y))
                    .all(|other| other != tile)
            );
        }
        // Its resource markets too, each on a tile of its own, trading known kinds of
        // mana, none paying more for a unit than it asks.
        let markets = full.markets();
        assert!(!markets.is_empty());
        for (index, market) in markets.iter().enumerate() {
            let tile = market.tile;
            let (x, y) = tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != tile));
            assert!(cities.iter().all(|city| city.tile != tile));
            assert!(treasures.iter().all(|other| other.tile != tile));
            assert!(merchants.iter().all(|other| other.tile != tile));
            assert!(towers.iter().all(|other| other.tile != tile));
            assert!(camps.iter().all(|other| other.tile != tile));
            assert!(!training.contains(&tile));
            assert!(markets[..index].iter().all(|other| other.tile != tile));
            assert!(full.figures().iter().all(|figure| figure.tile != tile));
            assert!(
                full.placed_props()
                    .filter_map(|point| map.tile_at(point.x, point.y))
                    .all(|other| other != tile)
            );
            assert!(!market.rates.is_empty());
            for rate in &market.rates {
                assert!(
                    super::super::economy::Mana::named(&rate.kind).is_some(),
                    "{}",
                    rate.kind
                );
                assert!(rate.buy > 0 || rate.sell > 0, "{} is not traded", rate.kind);
                assert!(rate.buy == 0 || rate.sell <= rate.buy, "{}", rate.kind);
            }
        }
        // Its ruins too, each on a tile of its own, holding something known and guarded
        // by known kinds that fit a squad's grid.
        let ruins = full.ruins();
        assert!(!ruins.is_empty());
        for (index, ruin) in ruins.iter().enumerate() {
            let tile = ruin.tile;
            let (x, y) = tile;
            assert!(super::super::path::walkable(map.get(x, y).unwrap()));
            assert_ne!(tile, capital.tile);
            assert!(sites.iter().all(|site| site.tile != tile));
            assert!(cities.iter().all(|city| city.tile != tile));
            assert!(treasures.iter().all(|other| other.tile != tile));
            assert!(merchants.iter().all(|other| other.tile != tile));
            assert!(towers.iter().all(|other| other.tile != tile));
            assert!(camps.iter().all(|other| other.tile != tile));
            assert!(!training.contains(&tile));
            assert!(markets.iter().all(|other| other.tile != tile));
            assert!(ruins[..index].iter().all(|other| other.tile != tile));
            assert!(full.figures().iter().all(|figure| figure.tile != tile));
            assert!(
                full.placed_props()
                    .filter_map(|point| map.tile_at(point.x, point.y))
                    .all(|other| other != tile)
            );
            assert!(ruin.gold > 0 || !ruin.items.is_empty());
            for item in &ruin.items {
                assert!(super::super::items::named(item).is_some(), "{item}");
            }
            let mut guard = super::super::squad::Garrison::default();
            for unit in &ruin.guard {
                guard.add_named(&unit.kind, &unit.cell, None).unwrap();
            }
            assert!(!guard.units().is_empty(), "the ruins are guarded");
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
        let camp = "version = 1\n[[camps]]\nat = [5, 1]\nmercenaries = [\n\
            { kind = \"crimson_harbinger\" },\n\
            { kind = \"aegis_knight\", level = 3 },\n]";
        assert_eq!(
            SceneryConfig::parse(camp).unwrap().camps(),
            [CampPlacement {
                tile: (5, 1),
                mercenaries: vec![
                    MercenaryPlacement {
                        kind: "crimson_harbinger".to_owned(),
                        level: 1,
                    },
                    MercenaryPlacement {
                        kind: "aegis_knight".to_owned(),
                        level: 3,
                    },
                ],
            }]
        );
        let market = "version = 1\n[[markets]]\nat = [8, 2]\nmana = [\n\
            { kind = \"dawn\", buy = 10, sell = 5, stock = 40 },\n\
            { kind = \"ash\", sell = 6 },\n]";
        assert_eq!(
            SceneryConfig::parse(market).unwrap().markets(),
            [MarketPlacement {
                tile: (8, 2),
                rates: vec![
                    RatePlacement {
                        kind: "dawn".to_owned(),
                        buy: 10,
                        sell: 5,
                        stock: 40,
                    },
                    RatePlacement {
                        kind: "ash".to_owned(),
                        buy: 0,
                        sell: 6,
                        stock: 0,
                    },
                ],
            }]
        );
        let training = "version = 1\n[[training_camps]]\nat = [7, 3]";
        assert_eq!(
            SceneryConfig::parse(training).unwrap().training_camps(),
            [(7, 3)]
        );
        let tower = "version = 1\n[[towers]]\nat = [6, 2]\nspells = [\"hailstorm\"]";
        assert_eq!(
            SceneryConfig::parse(tower).unwrap().towers(),
            [TowerPlacement {
                tile: (6, 2),
                spells: vec!["hailstorm".to_owned()],
            }]
        );
        let merchant = "version = 1\n[[merchants]]\nat = [3, 4]\nwares = [\"tempered_sword\"]";
        assert_eq!(
            SceneryConfig::parse(merchant).unwrap().merchants(),
            [MerchantPlacement {
                tile: (3, 4),
                wares: vec!["tempered_sword".to_owned()],
            }]
        );
        let ruin = "version = 1\n[[ruins]]\nat = [9, 5]\ngold = 120\n\
            items = [\"warding_stone\"]\n\
            guard = [{ kind = \"crimson_harbinger\", cell = \"back middle\" }]";
        assert_eq!(
            SceneryConfig::parse(ruin).unwrap().ruins(),
            [RuinPlacement {
                tile: (9, 5),
                gold: 120,
                items: vec!["warding_stone".to_owned()],
                guard: vec![UnitPlacement {
                    kind: "crimson_harbinger".to_owned(),
                    cell: "back middle".to_owned(),
                }],
            }]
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
        assert_eq!(ground.vertices().len(), 4, "flat: a single square");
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
