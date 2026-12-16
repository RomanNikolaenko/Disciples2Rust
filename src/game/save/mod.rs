//! Saved games: the world map's state in versioned TOML files.
//!
//! Saves live in `saves/` of the game's per-user directory (see
//! [`crate::game::settings::config_dir`]): `autosave.toml`, rewritten as each of the
//! player's turns begins, and `save-<n>.toml`, a new one for each Save, `n` counting up.
//! A save is written to a temporary file that is then renamed over the target, so a
//! crash never leaves a half-written save.
//!
//! A save holds the map, the day, the player's gold and mana, every figure still standing (kind,
//! tile, side, facing, health, level and experience, movement points, skills, items, its
//! squad), the player's capital with its garrison and buildings, what the player has seen and where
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

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current format version, written on save.
pub const SAVE_VERSION: u32 = 12;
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
    /// What the player has seen of the map: a line a row, `#` seen and `.` not.
    pub seen: Vec<String>,
    pub figures: Vec<SavedFigure>,
    /// The player's mana: each kind's amount by its name (`dawn`, `ash`), kinds with
    /// none left out.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mana: BTreeMap<String, u32>,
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
    pub tile: [usize; 2],
    pub player: bool,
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

/// Reads a save, refusing one from a newer format or naming a map outside the assets.
pub fn read(path: &Path) -> Result<SaveGame, SaveError> {
    let text = std::fs::read_to_string(path).map_err(|source| SaveError::Read {
        path: path.to_owned(),
        source,
    })?;
    let save: SaveGame = toml::from_str(&text).map_err(|source| SaveError::Parse {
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
            sites: vec![SavedSite {
                tile: [29, 21],
                holder: 0,
            }],
            treasures_taken: vec![[25, 22], [26, 23]],
            spells: vec!["sunlance".into(), "morning_clarity".into()],
            spell_learned_this_turn: true,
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
                    tile: [24, 24],
                    player: true,
                    facing: 1.5,
                    health: 72,
                    level: 2,
                    experience: 15,
                    moves: 34,
                    leader_cell: Some("front middle".into()),
                    skills: vec!["might".into(), "pathfinder".into()],
                    skill_picks: 1,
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
                    tile: [30, 22],
                    player: false,
                    facing: -0.5,
                    health: 100,
                    level: 1,
                    experience: 0,
                    moves: 80,
                    leader_cell: None,
                    units: Vec::new(),
                    skills: Vec::new(),
                    skill_picks: 0,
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
