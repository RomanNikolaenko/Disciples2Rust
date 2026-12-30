//! Saved games: the world map's state in versioned TOML files.
//!
//! Saves live in `saves/` of the game's per-user directory (see
//! [`crate::game::settings::config_dir`]): `autosave.toml`, rewritten as each of the
//! player's turns begins, and `save-<n>.toml`, a new one for each Save, `n` counting up.
//! A save is written to a temporary file that is then renamed over the target, so a
//! crash never leaves a half-written save.
//!
//! A save holds the map, the day, the player's and the rival's gold and mana, every figure still
//! standing (kind, tile, side, whether neutral, facing, health, level and experience, movement
//! points, skills, items, its squad), the player's capital with its garrison and buildings, what the player has seen and where
//! the camera looks. Not saved: a planned way (the next order shows it again), a battle (there is
//! no saving during one) and land changes made with the keys 1-9 (a developer tool).
//!
//! Format history:
//! - 1: the first format.
//! - 2: figures lead squads: `leader_cell` and `units` (kind, place, health). A save of
//!   format 1 loads with every figure leading nobody, from the front line's middle.
//! - 3: experience: `level` and `experience` of figures and units, and the player's
//!   `gold`. An older save loads with everyone at the first level and no gold.
//! - 4: hero skills: a figure's `skills` and `skill_picks` (levels gained without a
//!   skill chosen yet). In an older save a hero owes a skill for each level above the
//!   first (see [`SavedFigure::owed_picks`]).
//! - 5: the player's capital: its tile and its `garrison`. An older save loads with the
//!   capital and garrison the map starts with.
//! - 6: the player's `mana`, by kind. An older save loads with none.
//! - 7: the gold mines and mana sources someone holds (`sites`, by tile). An older save
//!   loads with all of them nobody's.
//! - 8: the map's `cities`, by tile: each one's holder, level and garrison. An older
//!   save loads with the cities the map starts with.
//! - 9: the capital's `buildings` (by name) and whether one went up this turn
//!   (`built_this_turn`). An older save loads with none built.
//! - 10: a figure's items, by name: those it wears (`worn`) and carries (`bag`). An
//!   older save loads with nobody having any.
//! - 11: the treasures and bags of goods taken off the map (`treasures_taken`, by tile).
//!   An older save loads with all of the map's still lying.
//! - 12: the spells the player's faction knows (`spells`, by name) and whether one was
//!   learned this turn (`spell_learned_this_turn`). An older save loads with none known.
//! - 13: the spells cast this turn (`spells_cast`, by name) and a figure's spell `ward`
//!   (percent). An older save loads with none cast and nobody warded.
//! - 14: every merchant's wares left (`merchants`, by tile, the wares by name). An older
//!   save loads with each one's wares as the map gives them.
//! - 15: the spells known (`spells`) may name neutral spells, bought at a wizard's tower.
//!   Nothing else changed: an older save loads as it is.
//! - 16: every mercenary camp's mercenaries left this week (`camps`, by tile, each by
//!   kind and level). An older save loads with each camp's mercenaries as the map gives
//!   them.
//! - 17: every resource market's mana left (`markets`, by tile, the mana by kind). An
//!   older save loads with each market's stock as the map gives it.
//! - 18: every ruin of the map (`ruins`, by tile): whether it was looted and the units
//!   guarding it, wounds and all. An older save loads with the ruins as the map places
//!   them.
//! - 19: neutral figures (`neutral`), and the rival's treasury (`rival_gold`,
//!   `rival_mana`). In an older save no figure but the player's had ever moved: one
//!   stands where the map places it, and is neutral if the map's figure there is. The
//!   rival's treasury starts empty.
//! - 20: two players at one computer (`hotseat`): whose turn it was (`side`, 0 the
//!   Order of Dawn's, 1 the Ash Forge's) and what the Ash Forge's player has seen
//!   (`rival_seen`, as `seen` is the Order of Dawn's). An older save is a game against
//!   the computer, saved in the player's turn.
//! - 21: diplomacy between the two sides (`diplomacy`): war, peace or an alliance and
//!   the day it began, war declared and by whom, an offer waiting for its answer and
//!   the news a side is yet to learn. An older save loads at war, nothing under way.
//! - 22: a figure's own `name`, given by the player. In an older save everyone goes by its
//!   kind's.
//! - 23: movement points (`moves`) are counted by 2 a step instead of 10, 22 a turn instead
//!   of 80. An older save's are read as the same share of a turn.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current format version, written on save.
pub const SAVE_VERSION: u32 = 23;
const AUTOSAVE: &str = "autosave.toml";
const PREFIX: &str = "save-";
const EXTENSION: &str = "toml";

/// One saved game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveGame {
    pub version: u32,
    /// The map's directory relative to the assets directory, e.g. `maps/plain`.
    pub map: String,
    /// When it was written, seconds since the Unix epoch.
    pub saved_at: u64,
    /// The day, from 1; a save is always made on the player's turn.
    pub day: u32,
    /// The player's treasury.
    #[serde(default)]
    pub gold: u32,
    /// The map point at the middle of the view, and the camera's turn (radians).
    pub camera: [f32; 2],
    pub camera_yaw: f32,
    /// The selected figure, an index into `figures`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<usize>,
    /// What the player (the Order of Dawn's) has seen of the map: a line a row, `#` seen
    /// and `.` not.
    pub seen: Vec<String>,
    pub figures: Vec<SavedFigure>,
    /// The player's mana: each kind's amount by its name (`dawn`, `ash`), kinds with
    /// none left out.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mana: BTreeMap<String, u32>,
    /// The rival's treasury: its gold, and its mana as the player's is kept.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rival_gold: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rival_mana: BTreeMap<String, u32>,
    /// Two players at one computer: a person plays the rival's side too.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hotseat: bool,
    /// The side whose turn it was (0 the player's, 1 the rival's; a game against the
    /// computer is saved in the player's).
    #[serde(default, skip_serializing_if = "is_zero_side")]
    pub side: usize,
    /// What the rival's player has seen, as `seen` (two players only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rival_seen: Vec<String>,
    /// How the two sides stand; none: at war, with nothing under way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diplomacy: Option<SavedDiplomacy>,
    /// The player's capital, if the map has one (`None` in a save from before capitals:
    /// the map's own is used).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capital: Option<SavedCapital>,
    /// The map's gold mines and mana sources that someone holds (the rest are
    /// nobody's).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<SavedSite>,
    /// Every city of the map (a map's city missing here starts as the map places it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cities: Vec<SavedCity>,
    /// The tiles of the map's treasures and bags of goods that were taken (the rest
    /// still lie there).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub treasures_taken: Vec<[usize; 2]>,
    /// The spells the player's faction knows, by name (see `game::world::spells`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spells: Vec<String>,
    /// A spell was learned this turn: no other may be until the next.
    #[serde(default, skip_serializing_if = "is_false")]
    pub spell_learned_this_turn: bool,
    /// The spells cast this turn, by name: each waits for the next.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spells_cast: Vec<String>,
    /// Every merchant of the map and the wares it has left (a map's merchant missing
    /// here keeps the wares the map gives it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merchants: Vec<SavedMerchant>,
    /// Every mercenary camp of the map and the mercenaries it has left this week (a
    /// map's camp missing here has all the map gives it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub camps: Vec<SavedCamp>,
    /// Every resource market of the map and the mana it has left (a map's market
    /// missing here has the stock the map gives it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markets: Vec<SavedMarket>,
    /// Every ruin of the map, looted or not, and its guard (a map's ruin missing here
    /// stands as the map places it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruins: Vec<SavedRuin>,
}

/// A ruin of the map, by its tile: whether someone looted it, and the units guarding
/// it (none once beaten).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedRuin {
    pub tile: [usize; 2],
    #[serde(default, skip_serializing_if = "is_false")]
    pub looted: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guard: Vec<SavedUnit>,
}

/// A resource market of the map, by its tile, and the mana it has left: each kind it
/// trades by its name (`dawn`, `ash`), none left as 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedMarket {
    pub tile: [usize; 2],
    #[serde(default)]
    pub mana: BTreeMap<String, u32>,
}

/// A mercenary camp of the map, by its tile, and the mercenaries it has left this week
/// (none when all are hired).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCamp {
    pub tile: [usize; 2],
    #[serde(default)]
    pub mercenaries: Vec<SavedMercenary>,
}

/// A mercenary left in a camp: its kind by name (see `game::world::figure::kind_named`)
/// and its level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedMercenary {
    pub kind: String,
    pub level: u32,
}

/// A merchant of the map, by its tile, and the wares it has left, by name (none when it
/// sold out).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedMerchant {
    pub tile: [usize; 2],
    #[serde(default)]
    pub wares: Vec<String>,
}

/// A city of the map, by its tile: the side holding it (0: the player's; `None`:
/// nobody), its level and the units that guard it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCity {
    pub tile: [usize; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<usize>,
    pub level: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub garrison: Vec<SavedUnit>,
}

/// How the two sides stand (see `docs/design.md` "Diplomacy"). Sides are 0 (the Order of
/// Dawn) and 1 (the Ash Forge); stances are `war`, `peace` and `alliance`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDiplomacy {
    pub stance: String,
    /// The day the stance began (0: at the start).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub since: u32,
    /// The side that declared war: it begins as that side's next turn begins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub war_declared_by: Option<usize>,
    /// An offer waiting for its answer: the side that made it, and the stance offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offer_from: Option<usize>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub offer: String,
    /// News a side learns as its turn begins: the side, what it is told (`accepted`,
    /// `refused` or `war_declared`) and about which stance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub news_to: Option<usize>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub news: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub news_stance: String,
}

/// A gold mine or mana source of the map, by its tile, and the side holding it (0: the
/// player's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSite {
    pub tile: [usize; 2],
    pub holder: usize,
}

/// The player's capital and the units it keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCapital {
    pub tile: [usize; 2],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub garrison: Vec<SavedUnit>,
    /// The buildings that stand, by name (see `game::world::buildings`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buildings: Vec<String>,
    /// A building went up this turn: no other may until the next.
    #[serde(default, skip_serializing_if = "is_false")]
    pub built_this_turn: bool,
}

/// A figure on the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedFigure {
    /// The kind, as maps name it (see `game::world::figure::kind_named`).
    pub kind: String,
    /// What the player calls it, if not by its kind's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub tile: [usize; 2],
    pub player: bool,
    /// Nobody's: a guard that never leaves its tile (a figure neither the player's nor
    /// neutral is the rival's).
    #[serde(default, skip_serializing_if = "is_false")]
    pub neutral: bool,
    /// Turn about +Y, radians.
    pub facing: f32,
    pub health: u32,
    /// Its level, from 1, and experience towards the next.
    #[serde(default = "first_level")]
    pub level: u32,
    #[serde(default)]
    pub experience: u32,
    /// Movement points left this turn.
    pub moves: u32,
    /// Where it stands in its squad, e.g. "front middle"; the front line's middle when
    /// missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leader_cell: Option<String>,
    /// The skills it has learned, by their save names (e.g. "shield_wall"). Plain
    /// values come before `units`, which TOML writes as tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Levels it has gained without choosing a skill yet.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub skill_picks: u32,
    /// A spell's ward on its squad (percent of damage not taken), until its side's next
    /// turn.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ward: u32,
    /// The items it wears, by their save names (e.g. "warding_stone"), in the order of
    /// its places (see `game::world::items::PLACES`), and those it carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worn: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bag: Vec<String>,
    /// The units it leads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<SavedUnit>,
}

impl SavedFigure {
    /// The skills it still has to choose, in a save of format `version`: a save from
    /// before skills owes one for each level above the first.
    pub fn owed_picks(&self, version: u32) -> u32 {
        if version >= 4 {
            self.skill_picks
        } else {
            self.level.saturating_sub(1)
        }
    }
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

fn is_zero_side(value: &usize) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// A unit in a figure's squad.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedUnit {
    /// The kind, as maps name it.
    pub kind: String,
    /// Its place, e.g. "back top" (see `game::world::squad::Cell`).
    pub cell: String,
    pub health: u32,
    /// Its level, from 1, and experience towards the next step.
    #[serde(default = "first_level")]
    pub level: u32,
    #[serde(default)]
    pub experience: u32,
}

/// The level of a fighter an older save does not give one.
fn first_level() -> u32 {
    1
}

#[derive(Debug, Error)]
pub enum SaveError {
    #[error("failed to read `{path}`: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse `{path}`: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("`{path}` is a save of format {version}; this game reads up to {SAVE_VERSION}")]
    Newer { path: PathBuf, version: u32 },
    #[error("`{path}` names the map `{map}`, which is not a map directory")]
    BadMap { path: PathBuf, map: String },
    #[error("failed to serialize a save: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("failed to write `{path}`: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// A save found on disk, for the list of saves.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveEntry {
    pub path: PathBuf,
    /// `None` for the autosave, else the `n` of `save-<n>.toml`.
    pub number: Option<u32>,
    pub day: u32,
    pub saved_at: u64,
}

/// Where saves live for the current user, if a config directory can be determined.
pub fn saves_dir() -> Option<PathBuf> {
    Some(crate::game::settings::config_dir()?.join("saves"))
}

/// Seconds since the Unix epoch now (0 if the clock is before it).
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Movement points `moves` of a save from before format 23, in today's: 22 for 80, a figure
/// that had any left keeping some.
fn moves_from_80(moves: u32) -> u32 {
    let today = (u64::from(moves) * 22).div_ceil(80);
    u32::try_from(today).unwrap_or(u32::MAX)
}

/// Reads a save, refusing one from a newer format or naming a map outside the assets. Its
/// movement points are today's, whatever its format.
pub fn read(path: &Path) -> Result<SaveGame, SaveError> {
    let text = std::fs::read_to_string(path).map_err(|source| SaveError::Read {
        path: path.to_owned(),
        source,
    })?;
    let mut save: SaveGame = toml::from_str(&text).map_err(|source| SaveError::Parse {
        path: path.to_owned(),
        source,
    })?;
    if save.version > SAVE_VERSION {
        return Err(SaveError::Newer {
            path: path.to_owned(),
            version: save.version,
        });
    }
    // A plain relative path, so a save cannot point the game at files elsewhere.
    let map = Path::new(&save.map);
    if save.map.is_empty()
        || !map
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(SaveError::BadMap {
            path: path.to_owned(),
            map: save.map,
        });
    }
    if save.version < 23 {
        for figure in &mut save.figures {
            figure.moves = moves_from_80(figure.moves);
        }
    }
    Ok(save)
}

/// Writes `save` over the autosave in `dir`; returns its path.
pub fn write_autosave(dir: &Path, save: &SaveGame) -> Result<PathBuf, SaveError> {
    let path = dir.join(AUTOSAVE);
    write(&path, save)?;
    Ok(path)
}

/// Writes `save` as a new numbered save in `dir`, after the highest number there;
/// returns its path.
pub fn write_new(dir: &Path, save: &SaveGame) -> Result<PathBuf, SaveError> {
    let last = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| save_number(&entry.path()))
        .max()
        .unwrap_or(0);
    let path = dir.join(format!("{PREFIX}{}.{EXTENSION}", last + 1));
    write(&path, save)?;
    Ok(path)
}

/// The saves in `dir` that can be read, newest first. Unreadable ones are logged and
/// left out (and left alone).
pub fn list(dir: &Path) -> Vec<SaveEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut saves: Vec<SaveEntry> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter_map(|path| {
            let number = save_number(&path);
            let autosave = path.file_name().is_some_and(|name| name == AUTOSAVE);
            if number.is_none() && !autosave {
                return None;
            }
            match read(&path) {
                Ok(save) => Some(SaveEntry {
                    path,
                    number,
                    day: save.day,
                    saved_at: save.saved_at,
                }),
                Err(error) => {
                    tracing::error!("a save is left out of the list: {error}");
                    None
                }
            }
        })
        .collect();
    saves.sort_by(|a, b| {
        b.saved_at
            .cmp(&a.saved_at)
            .then_with(|| b.number.cmp(&a.number))
    });
    saves
}

/// The `n` of a `save-<n>.toml` path.
fn save_number(path: &Path) -> Option<u32> {
    if path.extension()? != EXTENSION {
        return None;
    }
    path.file_stem()?
        .to_str()?
        .strip_prefix(PREFIX)?
        .parse()
        .ok()
}

/// Writes atomically: a temporary file in the same directory is renamed over `path`.
fn write(path: &Path, save: &SaveGame) -> Result<(), SaveError> {
    let text = toml::to_string_pretty(save)?;
    let write_error = |source| SaveError::Write {
        path: path.to_owned(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(write_error)?;
    }
    let temp = path.with_extension("toml.tmp");
    std::fs::write(&temp, text).map_err(write_error)?;
    std::fs::rename(&temp, path).map_err(write_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("disciples2rust-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn sample(day: u32, saved_at: u64) -> SaveGame {
        SaveGame {
            version: SAVE_VERSION,
            map: "maps/plain".into(),
            saved_at,
            day,
            gold: 140,
            camera: [24.5, 20.25],
            camera_yaw: 0.75,
            selected: Some(0),
            seen: vec!["#..".into(), ".##".into()],
            mana: BTreeMap::from([("dawn".to_owned(), 30)]),
            rival_gold: 85,
            rival_mana: BTreeMap::from([("ash".to_owned(), 12)]),
            hotseat: true,
            side: 1,
            rival_seen: vec!["..#".into(), "#..".into()],
            diplomacy: Some(SavedDiplomacy {
                stance: "peace".into(),
                since: 4,
                war_declared_by: None,
                offer_from: Some(1),
                offer: "alliance".into(),
                news_to: Some(1),
                news: "accepted".into(),
                news_stance: "peace".into(),
            }),
            sites: vec![SavedSite {
                tile: [29, 23],
                holder: 0,
            }],
            treasures_taken: vec![[24, 22], [27, 23]],
            spells: vec!["sunlance".into(), "morning_clarity".into()],
            spell_learned_this_turn: true,
            spells_cast: vec!["sunlance".into()],
            merchants: vec![
                SavedMerchant {
                    tile: [21, 26],
                    wares: vec!["healing_draught".into(), "warding_stone".into()],
                },
                SavedMerchant {
                    tile: [30, 30],
                    wares: Vec::new(),
                },
            ],
            camps: vec![SavedCamp {
                tile: [30, 26],
                mercenaries: vec![SavedMercenary {
                    kind: "underdark_blade_dancer".into(),
                    level: 2,
                }],
            }],
            markets: vec![SavedMarket {
                tile: [22, 22],
                mana: BTreeMap::from([("dawn".to_owned(), 0), ("ash".to_owned(), 45)]),
            }],
            ruins: vec![
                SavedRuin {
                    tile: [32, 21],
                    looted: false,
                    guard: vec![SavedUnit {
                        kind: "crimson_harbinger".into(),
                        cell: "back middle".into(),
                        health: 12,
                        level: 1,
                        experience: 0,
                    }],
                },
                SavedRuin {
                    tile: [5, 6],
                    looted: true,
                    guard: Vec::new(),
                },
            ],
            cities: vec![
                SavedCity {
                    tile: [29, 29],
                    holder: Some(0),
                    level: 2,
                    garrison: Vec::new(),
                },
                SavedCity {
                    tile: [34, 25],
                    holder: None,
                    level: 1,
                    garrison: vec![SavedUnit {
                        kind: "crimson_harbinger".into(),
                        cell: "back middle".into(),
                        health: 40,
                        level: 1,
                        experience: 0,
                    }],
                },
            ],
            capital: Some(SavedCapital {
                tile: [26, 26],
                garrison: vec![SavedUnit {
                    kind: "aegis_knight".into(),
                    cell: "back bottom".into(),
                    health: 70,
                    level: 2,
                    experience: 12,
                }],
                buildings: vec!["gilded_hall".into()],
                built_this_turn: true,
            }),
            figures: vec![
                SavedFigure {
                    kind: "paladin".into(),
                    name: Some("Морґул \"Сірий\"".into()),
                    tile: [24, 24],
                    player: true,
                    neutral: false,
                    facing: 1.5,
                    health: 72,
                    level: 2,
                    experience: 15,
                    moves: 14,
                    leader_cell: Some("front middle".into()),
                    skills: vec!["might".into(), "pathfinder".into()],
                    skill_picks: 1,
                    ward: 25,
                    worn: vec!["tempered_sword".into(), "seal_of_command".into()],
                    bag: vec!["warding_stone".into()],
                    units: vec![
                        SavedUnit {
                            kind: "aegis_knight".into(),
                            cell: "front top".into(),
                            health: 64,
                            level: 1,
                            experience: 50,
                        },
                        SavedUnit {
                            kind: "dragon".into(),
                            cell: "front bottom".into(),
                            health: 300,
                            level: 3,
                            experience: 0,
                        },
                    ],
                },
                SavedFigure {
                    kind: "aegis_knight".into(),
                    name: None,
                    tile: [30, 22],
                    player: false,
                    neutral: true,
                    facing: -0.5,
                    health: 100,
                    level: 1,
                    experience: 0,
                    moves: 22,
                    leader_cell: None,
                    units: Vec::new(),
                    skills: Vec::new(),
                    skill_picks: 0,
                    ward: 0,
                    worn: Vec::new(),
                    bag: Vec::new(),
                },
            ],
        }
    }

    #[test]
    fn saves_round_trip_and_number_up() {
        let dir = temp_dir("round-trip");
        let first = write_new(&dir, &sample(2, 100)).expect("written");
        let second = write_new(&dir, &sample(3, 200)).expect("written");
        assert_eq!(first.file_name().unwrap(), "save-1.toml");
        assert_eq!(second.file_name().unwrap(), "save-2.toml");
        assert_eq!(read(&first).expect("read"), sample(2, 100));
        let auto = write_autosave(&dir, &sample(4, 150)).expect("written");
        write_autosave(&dir, &sample(5, 300)).expect("rewritten");
        assert_eq!(read(&auto).expect("read").day, 5);
        assert!(
            !dir.join("autosave.toml.tmp").exists(),
            "temp file renamed away"
        );

        // Newest first; a stray file and a broken save are left out.
        std::fs::write(dir.join("notes.txt"), "not a save").unwrap();
        std::fs::write(dir.join("save-9.toml"), "day = ").unwrap();
        let listed: Vec<(Option<u32>, u32)> = list(&dir)
            .into_iter()
            .map(|entry| (entry.number, entry.day))
            .collect();
        assert_eq!(listed, [(None, 5), (Some(2), 3), (Some(1), 2)]);
        // Numbering goes on after the highest name, readable or not.
        let next = write_new(&dir, &sample(6, 400)).expect("written");
        assert_eq!(next.file_name().unwrap(), "save-10.toml");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_first_format_save_reads_with_empty_squads() {
        let dir = temp_dir("format-1");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save-1.toml");
        let text = r##"
version = 1
map = "maps/plain"
saved_at = 5
day = 3
camera = [1.0, 2.0]
camera_yaw = 0.5
seen = ["#."]

[[figures]]
kind = "paladin"
tile = [1, 0]
player = true
facing = 0.0
health = 90
moves = 80
"##;
        std::fs::write(&path, text).unwrap();
        let save = read(&path).expect("read");
        assert_eq!(save.figures[0].leader_cell, None);
        assert!(save.figures[0].units.is_empty());
        assert_eq!((save.figures[0].level, save.figures[0].experience), (1, 0));
        assert_eq!(save.figures[0].moves, 22, "all of a turn's points still");
        assert_eq!(save.gold, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_format_save_reads_at_the_first_level() {
        let dir = temp_dir("format-2");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save-1.toml");
        let text = r##"
version = 2
map = "maps/plain"
saved_at = 5
day = 3
camera = [1.0, 2.0]
camera_yaw = 0.5
seen = ["#."]

[[figures]]
kind = "paladin"
tile = [1, 0]
player = true
facing = 0.0
health = 90
moves = 80
leader_cell = "front middle"

[[figures.units]]
kind = "aegis_knight"
cell = "front top"
health = 40
"##;
        std::fs::write(&path, text).unwrap();
        let save = read(&path).expect("read");
        let unit = &save.figures[0].units[0];
        assert_eq!((unit.health, unit.level, unit.experience), (40, 1, 0));
        assert_eq!((save.figures[0].level, save.gold), (1, 0));
        assert!(save.figures[0].skills.is_empty());
        assert!(save.figures[0].worn.is_empty() && save.figures[0].bag.is_empty());
        assert_eq!(save.capital, None, "the map's own capital is used");
        assert!(save.mana.is_empty());
        assert!(save.sites.is_empty());
        assert!(save.cities.is_empty());
        assert!(save.treasures_taken.is_empty());
        assert!(save.spells.is_empty() && !save.spell_learned_this_turn);
        assert!(save.spells_cast.is_empty() && save.figures[0].ward == 0);
        assert!(save.merchants.is_empty(), "the map's wares are kept");
        assert!(save.camps.is_empty(), "the map's mercenaries are kept");
        assert!(save.markets.is_empty(), "the map's stock is kept");
        assert!(
            save.ruins.is_empty(),
            "the map's ruins stand as it places them"
        );
        assert!(!save.figures[0].neutral);
        assert_eq!(save.rival_gold, 0);
        assert!(save.rival_mana.is_empty());
        assert!(!save.hotseat && save.side == 0 && save.rival_seen.is_empty());
        assert_eq!(save.diplomacy, None, "at war, nothing under way");
        assert_eq!(save.figures[0].owed_picks(save.version), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_capital_from_before_buildings_reads_with_none() {
        let text = r##"
tile = [26, 26]

[[garrison]]
kind = "aegis_knight"
cell = "front top"
health = 40
"##;
        let capital: SavedCapital = toml::from_str(text).expect("parse");
        assert!(capital.buildings.is_empty());
        assert!(!capital.built_this_turn);
        assert_eq!(capital.garrison.len(), 1);
        // Nothing built writes nothing new.
        let written = toml::to_string(&capital).expect("write");
        assert!(!written.contains("buildings") && !written.contains("built_this_turn"));
    }

    #[test]
    fn older_movement_points_are_read_as_the_same_share_of_a_turn() {
        let dir = temp_dir("format-22");
        for (saved, today) in [(80, 22), (40, 11), (10, 3), (1, 1), (0, 0)] {
            let mut save = sample(1, 1);
            save.figures[0].moves = saved;
            save.version = 22;
            let path = write_autosave(&dir, &save).expect("written");
            assert_eq!(read(&path).expect("read").figures[0].moves, today);
            // One saved today is read as it is.
            save.version = SAVE_VERSION;
            let path = write_autosave(&dir, &save).expect("written");
            assert_eq!(read(&path).expect("read").figures[0].moves, saved);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hero_from_before_skills_owes_one_for_each_level_gained() {
        let mut figure = sample(1, 1).figures.remove(0);
        figure.level = 3;
        assert_eq!(figure.owed_picks(3), 2);
        assert_eq!(figure.owed_picks(SAVE_VERSION), 1, "a new save says");
    }

    #[test]
    fn saves_from_a_newer_format_or_naming_odd_maps_are_refused() {
        let dir = temp_dir("refused");
        let mut newer = sample(1, 1);
        newer.version = SAVE_VERSION + 1;
        let path = write_new(&dir, &newer).expect("written");
        assert!(matches!(read(&path), Err(SaveError::Newer { .. })));
        for map in ["", "../outside", "/maps/plain"] {
            let mut odd = sample(1, 1);
            odd.map = map.into();
            let path = write_autosave(&dir, &odd).expect("written");
            assert!(
                matches!(read(&path), Err(SaveError::BadMap { .. })),
                "{map}"
            );
        }
        assert!(list(&dir).is_empty());
        assert!(list(&dir.join("missing")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
