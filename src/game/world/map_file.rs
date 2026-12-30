//! A map's file, `assets/maps/<name>/map.toml`: everything that makes one map differ from
//! another, and nothing else. What maps are made of (the lands, the props) is shared by all
//! of them (see `super::landscape`), and names here refer to it.
//!
//! - `tiles`, the terrain, and `lands`, the land of every tile: a letter a tile, row by row
//!   from the north. A piece of the map is given another land by changing its letters; the
//!   ground, its borders and what grows on it follow.
//! - `seed`: another number lays out what grows by itself another way.
//! - `bare`: tiles where nothing grows by itself.
//! - [[props]]: props placed by hand (see [`PlacedProp`]).
//! - [heights]: optional relief, hills raised from a landscape height map (see `super::relief`).
//! - [[figures]], [capital], [[cities]] and the other places.
//!
//! What a tile looks like depends on the tile alone, its land and the seed, never on the
//! rest of the map: changing one piece leaves all others as they were.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::Vec2;
use serde::Deserialize;

use super::lands::LandMap;
use super::landscape::Landscape;
use super::map::TerrainMap;
use super::relief::Hill;

const MAP_VERSION: u32 = 2;

#[derive(Debug, thiserror::Error)]
pub enum MapError {
    #[error("cannot read map {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("map {path}: {problem}")]
    Invalid { path: PathBuf, problem: String },
}

/// The file as it is written.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MapFile {
    version: u32,
    #[serde(default)]
    seed: u32,
    tiles: Vec<String>,
    /// All of the first land when not given.
    #[serde(default)]
    lands: Vec<String>,
    #[serde(default)]
    bare: Vec<[usize; 2]>,
    #[serde(default)]
    heights: Option<HeightsFile>,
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

/// One prop the map places by hand, besides what grows by itself.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PropFile {
    /// Its kind's name (see `super::landscape`).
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

fn default_floor() -> f32 {
    0.15
}
fn default_hill_size() -> f32 {
    16.0
}
fn default_peak() -> f32 {
    3.0
}
fn one() -> f32 {
    1.0
}

/// A prop placed by hand. In its kind's own look it dresses as what grows on the land under
/// it: the same rock is mossy in the green land and bare in the snow, and changes with the
/// land. Named in another look ("bare_rock_1"), it keeps it on any land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PlacedProp {
    /// Index into [`Landscape::kinds`].
    pub kind: usize,
    /// Map point of its base.
    pub at: Vec2,
    /// Turn about the vertical, radians.
    pub turn: f32,
    /// Scale on top of the kind's size.
    pub size: f32,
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

/// The map's relief, resolved (see [`HeightsFile`]); at least one hill.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HeightsConfig {
    /// Every height map the hills use, once each; [`Hill::map`] indexes it.
    pub maps: Vec<String>,
    pub floor: f32,
    pub hills: Vec<Hill>,
}

/// A map as its file describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldMap {
    pub terrain: TerrainMap,
    /// The land of every tile as the map starts.
    pub lands: LandMap,
    pub(super) seed: u32,
    /// Tiles where nothing grows by itself.
    pub(super) bare: Vec<(usize, usize)>,
    pub(super) heights: Option<HeightsConfig>,
    pub(super) props: Vec<PlacedProp>,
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

impl WorldMap {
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

    /// Every tile where the map stands a figure or a place.
    pub fn taken_tiles(&self) -> Vec<(usize, usize)> {
        (self.figures.iter().map(|figure| figure.tile))
            .chain(self.capital.iter().map(|capital| capital.tile))
            .chain(self.sites.iter().map(|site| site.tile))
            .chain(self.cities.iter().map(|city| city.tile))
            .chain(self.treasures.iter().map(|treasure| treasure.tile))
            .chain(self.merchants.iter().map(|merchant| merchant.tile))
            .chain(self.towers.iter().map(|tower| tower.tile))
            .chain(self.camps.iter().map(|camp| camp.tile))
            .chain(self.training_camps.iter().copied())
            .chain(self.markets.iter().map(|market| market.tile))
            .chain(self.ruins.iter().map(|ruin| ruin.tile))
            .collect()
    }

    /// The map points the props placed by hand stand on (figures walk round them).
    pub fn placed_props(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.props.iter().map(|prop| prop.at)
    }

    /// Reads the map at `path`, made of what `landscape` has.
    pub fn load(path: &Path, landscape: &Landscape) -> Result<Self, MapError> {
        let text = std::fs::read_to_string(path).map_err(|source| MapError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(&text, landscape).map_err(|problem| MapError::Invalid {
            path: path.to_owned(),
            problem,
        })
    }

    pub(super) fn parse(text: &str, landscape: &Landscape) -> Result<Self, String> {
        let file: MapFile = toml::from_str(text).map_err(|error| error.to_string())?;
        if file.version != MAP_VERSION {
            return Err(format!(
                "unsupported version {} (expected {MAP_VERSION})",
                file.version
            ));
        }
        let terrain = TerrainMap::from_letters(&file.tiles)?;
        let (width, height) = (terrain.width(), terrain.height());
        let letters: Vec<char> = landscape.lands.iter().map(|land| land.letter).collect();
        let border = landscape.ground.border;
        let lands = if file.lands.is_empty() {
            LandMap::of_first(width, height, letters.len(), border)
        } else {
            LandMap::from_letters(&file.lands, &letters, border)?
        };
        if (lands.width(), lands.height()) != (width, height) {
            return Err(format!(
                "`lands` is {} x {} tiles, `tiles` {width} x {height}",
                lands.width(),
                lands.height()
            ));
        }
        let props = (file.props.iter())
            .map(|prop| {
                let kind = (landscape.kind_named(&prop.kind))
                    .ok_or_else(|| format!("unknown prop {:?}", prop.kind))?;
                let at = Vec2::from(prop.at);
                if !at.is_finite() || !prop.turn.is_finite() || !prop.size.is_finite() {
                    return Err(format!(
                        "a {:?} prop: `at`, `turn` and `size` must be finite numbers",
                        prop.kind
                    ));
                }
                Ok(PlacedProp {
                    kind,
                    at,
                    turn: prop.turn.to_radians(),
                    size: prop.size.max(0.0),
                })
            })
            .collect::<Result<Vec<PlacedProp>, String>>()?;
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
            terrain,
            lands,
            seed: file.seed,
            bare: file.bare.iter().map(|&[x, y]| (x, y)).collect(),
            heights,
            props,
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

#[cfg(test)]
mod tests {
    use super::super::data;
    use super::super::scenery::{PROP_EDGE_MARGIN, build_relief};
    use super::super::squad::{Cell, Squad};
    use super::*;
    use crate::game::world::map::Terrain;

    /// Two lands and a rock with two looks to make maps of.
    fn small_landscape() -> Landscape {
        let land = |key: &str, letter: char| {
            format!(
                "[[land]]\nkey = \"{key}\"\nname = \"{key}\"\nuk = \"{key}\"\nletter = \"{letter}\"\n"
            )
        };
        let props = "[[prop]]\nkey = \"rock\"\nmodel = \"r.fbx\"\nlooks = [\"bare\"]";
        data::landscape(&(land("green", 'g') + &land("snow", 's')), props).unwrap()
    }

    /// A map of 32 x 32 plains with `rest` in its file.
    fn parse(rest: &str) -> Result<WorldMap, String> {
        let row = format!("\"{}\",", ".".repeat(32));
        let text = format!("version = 2\ntiles = [{}]\n{rest}", row.repeat(32));
        WorldMap::parse(&text, &small_landscape())
    }

    #[test]
    fn a_map_says_the_land_of_every_tile() {
        let landscape = small_landscape();
        let text = "version = 2
seed = 7
tiles = [\"..~\", \"...\"]
lands = [\"ggs\", \"sgg\"]
bare = [[1, 0]]
";
        let map = WorldMap::parse(text, &landscape).unwrap();
        assert_eq!((map.terrain.width(), map.terrain.height()), (3, 2));
        assert_eq!((map.seed, &map.bare[..]), (7, &[(1, 0)][..]));
        let lands: Vec<Option<usize>> = [(0, 0), (1, 0), (2, 0), (0, 1), (1, 1), (2, 1)]
            .map(|(x, y)| map.lands.get(x, y))
            .to_vec();
        assert_eq!(lands, [0, 0, 1, 1, 0, 0].map(Some));
        assert_eq!(map.lands.count(), 2);
        // Without rows of lands, all of it is the first one.
        let plain = text.replace("lands = [\"ggs\", \"sgg\"]\n", "");
        let plain = WorldMap::parse(&plain, &landscape).unwrap();
        assert_eq!(plain.lands.get(2, 0), Some(0));
        // What is wrong with a file is told, with its place.
        for (from, to, told) in [
            ("version = 2", "version = 1", "version 1"),
            ("\"ggs\"", "\"gxs\"", "'x' (column 1, row 0)"),
            ("\"sgg\"", "\"sg\"", "row 1 of `lands`"),
            (", \"sgg\"", "", "`lands` is 3 x 1 tiles, `tiles` 3 x 2"),
            ("\"..~\"", "\"..?\"", "'?' at column 2, row 0"),
            ("\"...\"", "\"..\"", "row 1 is not 3 tiles wide"),
            ("seed = 7", "sead = 7", "sead"),
        ] {
            let problem = WorldMap::parse(&text.replace(from, to), &landscape).unwrap_err();
            assert!(problem.contains(told), "{to}: {problem}");
        }
        let missing = WorldMap::load(Path::new("does/not/exist/map.toml"), &landscape);
        assert!(matches!(missing, Err(MapError::Read { .. })));
    }

    /// The map "New game" opens: an empty plain, 48x48, that shows every land there is,
    /// each as a piece of a fair size.
    #[test]
    fn the_shipped_map_has_all_the_lands() {
        let map = full_map();
        assert_eq!((map.terrain.width(), map.terrain.height()), (48, 48));
        let mut tiles = vec![0; map.lands.count()];
        for y in 0..map.terrain.height() {
            for x in 0..map.terrain.width() {
                assert_eq!(map.terrain.get(x, y), Some(Terrain::Plains));
                tiles[map.lands.get(x, y).unwrap()] += 1;
            }
        }
        assert_eq!(tiles.len(), data::get().landscape.lands.len());
        assert!(tiles.iter().all(|&tiles| tiles > 200), "{tiles:?}");
    }

    /// The shipped map's terrain and lands with a full map's places and figures on it
    /// (tests/data/plain_places.toml: what stood there until it was cleared).
    fn full_map() -> WorldMap {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        // (The figures it ships with close the file; the full map has its own.)
        let shipped = read("assets/maps/plain/map.toml");
        let ground = shipped.split("\n[[figures]]").next().unwrap();
        let text = ground.to_owned() + "\n" + &read("tests/data/plain_places.toml");
        WorldMap::parse(&text, &data::get().landscape).unwrap()
    }

    /// The shipped map as the game walks it: its relief's mountains closed.
    fn shipped_ground(full: &WorldMap) -> TerrainMap {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut map = full.terrain.clone();
        let relief = build_relief(full.heights.as_ref(), &map, &assets);
        assert!(relief.is_flat(), "the plain map has no mountains");
        map.raise_mountains(|x, y| relief.is_mountain(x, y));
        map
    }

    #[test]
    fn the_shipped_maps_figures_are_units_the_game_ships() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        let text = read("maps/plain/map.toml");
        let map = WorldMap::parse(&text, &data::get().landscape).unwrap();
        let units = read("data/units.toml");
        assert!(map.figures().iter().any(|figure| figure.player));
        for figure in map.figures() {
            let squad = figure.squad.iter().map(|unit| &unit.kind);
            for kind in squad.chain([&figure.kind]) {
                let key = format!("\nkey = \"{kind}\"");
                assert!(units.replace('\r', "").contains(&key), "{kind}");
            }
        }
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
        for tile in full.taken_tiles() {
            assert!(ways.to(tile).is_some(), "{tile:?} is out of reach");
        }
        for (x, y) in (0..map.height()).flat_map(|y| (0..map.width()).map(move |x| (x, y))) {
            assert!(ways.to((x, y)).is_some(), "({x}, {y}) is cut off");
        }
    }

    /// What a full map places by hand stands on it, clear of its edges.
    #[test]
    fn the_plain_maps_props_stand_on_the_map() {
        let map = full_map();
        let size = Vec2::new(map.terrain.width() as f32, map.terrain.height() as f32);
        assert!(!map.props.is_empty());
        for prop in &map.props {
            let inside = prop.at.min(size - prop.at);
            assert!(inside.min_element() >= PROP_EDGE_MARGIN, "{prop:?}");
        }
    }

    #[test]
    fn props_are_placed_by_hand() {
        let text = "[[props]]
kind = \"bare_rock\"
at = [3.5, 4.5]
turn = 90
size = 2.0
";
        let map = parse(text).unwrap();
        let prop = map.props[0];
        assert_eq!((prop.kind, prop.at), (1, Vec2::new(3.5, 4.5)));
        assert!((prop.turn - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(prop.size, 2.0);
        assert_eq!(map.placed_props().collect::<Vec<Vec2>>(), [prop.at]);
        let problem = parse(&text.replace("bare_rock", "oak")).unwrap_err();
        assert!(problem.contains("unknown prop \"oak\""), "{problem}");
        assert!(parse(&text.replace("3.5", "nan")).is_err());
    }

    #[test]
    fn figures_are_listed_with_their_tiles() {
        let text = "[[figures]]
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
        let config = parse(text).unwrap();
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
        assert!(parse("").unwrap().figures().is_empty());
        assert!(parse("[[figures]]\nkind = \"hero\"").is_err());
    }

    #[test]
    fn figures_bring_their_squads() {
        let text = "[[figures]]
kind = \"paladin\"
at = [24, 24]
cell = \"back top\"
squad = [{ kind = \"aegis_knight\", cell = \"front top\" }]
items = [\"warding_stone\"]
";
        let config = parse(text).unwrap();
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
        let text = "[[bags]]
at = [26, 23]
items = [\"warding_stone\", \"healing_draught\"]
[[treasures]]
at = [25, 22]
gold = 150
[[treasures]]
at = [22, 21]
mana = { dawn = 15 }
";
        let config = parse(text).unwrap();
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
        let camp = "[[camps]]\nat = [5, 1]\nmercenaries = [\n\
            { kind = \"crimson_harbinger\" },\n\
            { kind = \"aegis_knight\", level = 3 },\n]";
        assert_eq!(
            parse(camp).unwrap().camps(),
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
        let market = "[[markets]]\nat = [8, 2]\nmana = [\n\
            { kind = \"dawn\", buy = 10, sell = 5, stock = 40 },\n\
            { kind = \"ash\", sell = 6 },\n]";
        assert_eq!(
            parse(market).unwrap().markets(),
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
        let training = "[[training_camps]]\nat = [7, 3]";
        assert_eq!(parse(training).unwrap().training_camps(), [(7, 3)]);
        let tower = "[[towers]]\nat = [6, 2]\nspells = [\"hailstorm\"]";
        assert_eq!(
            parse(tower).unwrap().towers(),
            [TowerPlacement {
                tile: (6, 2),
                spells: vec!["hailstorm".to_owned()],
            }]
        );
        let merchant = "[[merchants]]\nat = [3, 4]\nwares = [\"tempered_sword\"]";
        assert_eq!(
            parse(merchant).unwrap().merchants(),
            [MerchantPlacement {
                tile: (3, 4),
                wares: vec!["tempered_sword".to_owned()],
            }]
        );
        let ruin = "[[ruins]]\nat = [9, 5]\ngold = 120\n\
            items = [\"warding_stone\"]\n\
            guard = [{ kind = \"crimson_harbinger\", cell = \"back middle\" }]";
        assert_eq!(
            parse(ruin).unwrap().ruins(),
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
        assert!(parse("[[bags]]\nat = [1, 1]\ngold = 5").is_err());
        assert!(parse("[[treasures]]\nat = [1, 1]\nitems = []").is_err());
    }

    #[test]
    fn hills_share_their_height_maps_and_need_one() {
        let text = "[heights]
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
        let heights = parse(text).unwrap().heights.unwrap();
        assert_eq!(heights.maps, ["a.webp", "b.webp"]);
        let maps: Vec<usize> = heights.hills.iter().map(|hill| hill.map).collect();
        assert_eq!(maps, [0, 1, 0]);
        let second = heights.hills[1];
        assert_eq!((second.at, second.peak), (Vec2::new(9.0, 9.0), 2.0));
        assert!((second.turn - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(heights.hills[0].size, default_hill_size());
        let no_map = "[heights]
[[heights.hills]]
at = [4, 5]";
        assert!(parse(no_map).is_err());
        assert_eq!(parse("[heights]").unwrap().heights, None);
    }
}
