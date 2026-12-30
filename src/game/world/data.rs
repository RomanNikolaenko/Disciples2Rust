//! The game's data files, `assets/data`: one a type of thing (items, spells, skills,
//! units, buildings, the lands and the props of the maps), each entry with its names and numbers. What an entry *does* is
//! picked by name from the effects the code knows ([`Boost`], [`Effect`], [`SpellEffect`],
//! [`SkillEffect`]...), so numbers and new entries need no code, new effects do.
//!
//! The files are read once, as the game starts ([`load`]), and stay the same while it
//! runs. If one is missing or has a mistake, the game plays with the copy it was built
//! with, and the main menu says which file and line to look at ([`problem`]): half the
//! data of one version with half of another would only hide the mistake.
//!
//! The tests of the rules play with files of their own (`tests/data`), so that the game's
//! numbers can change without breaking them; one test here reads the shipped files.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::battle::{Affliction, Aid, Drain, Effect, MOST_ARMOR, Reach, Source, Threat, sure};
use super::buildings::{Building, Opens};
use super::death::DeathEffect;
use super::economy::Mana;
use super::figure::FigureKind;
use super::hire::Offer;
use super::items::{Boost, Item, Slot, Use};
use super::landscape::{LandsFile, Landscape, PropsFile};
use super::skills::{Skill, SkillEffect};
use super::spells::{Spell, SpellEffect, TOP_LEVEL};
use super::{buildings_view, fighter_window, hire_view, spells_view};

/// The files, in the order their texts go through this module.
const FILES: [&str; 7] = [ITEMS, SPELLS, SKILLS, UNITS, BUILDINGS, LANDS, PROPS];
const ITEMS: &str = "items.toml";
const SPELLS: &str = "spells.toml";
const SKILLS: &str = "skills.toml";
const UNITS: &str = "units.toml";
const BUILDINGS: &str = "buildings.toml";
pub(super) const LANDS: &str = "lands.toml";
pub(super) const PROPS: &str = "props.toml";

/// The files as they were when the game was built.
#[cfg(not(test))]
const BUILT_IN: [&str; 7] = [
    include_str!("../../../assets/data/items.toml"),
    include_str!("../../../assets/data/spells.toml"),
    include_str!("../../../assets/data/skills.toml"),
    include_str!("../../../assets/data/units.toml"),
    include_str!("../../../assets/data/buildings.toml"),
    include_str!("../../../assets/data/lands.toml"),
    include_str!("../../../assets/data/props.toml"),
];
/// What the tests of the rules play with.
#[cfg(test)]
const BUILT_IN: [&str; 7] = [
    include_str!("../../../tests/data/items.toml"),
    include_str!("../../../tests/data/spells.toml"),
    include_str!("../../../tests/data/skills.toml"),
    include_str!("../../../tests/data/units.toml"),
    include_str!("../../../tests/data/buildings.toml"),
    // No rules of the game, but looks: the shipped ones.
    include_str!("../../../assets/data/lands.toml"),
    include_str!("../../../assets/data/props.toml"),
];

/// Everything the files hold, in their order.
#[derive(Debug, Default)]
pub struct GameData {
    pub items: Vec<Item>,
    pub spells: Vec<Spell>,
    pub skills: Vec<Skill>,
    pub units: Vec<&'static FigureKind>,
    /// The units the capital hires as fighters, and as heroes.
    pub fighters: Vec<Offer>,
    pub heroes: Vec<Offer>,
    pub buildings: Vec<&'static Building>,
    /// What maps are made of.
    pub landscape: Landscape,
    /// The Ukrainian of every English name and text of the files.
    ukrainian: HashMap<&'static str, &'static str>,
    /// What is wrong with the files, if the built-in copy is used instead.
    problem: Option<String>,
}

static DATA: OnceLock<GameData> = OnceLock::new();

/// Reads the files of `dir`; to be called once, before anything asks for the data. A
/// mistake in them is logged and told by [`problem`], and the built-in copy is used.
pub fn load(dir: &Path) {
    let data = read_files(dir)
        .and_then(|texts| parse(texts.each_ref().map(String::as_str)))
        .unwrap_or_else(|error| {
            tracing::error!(dir = %dir.display(), "the game's data has a mistake: {error}");
            GameData {
                problem: Some(error.to_string()),
                ..built_in()
            }
        });
    tracing::info!(
        items = data.items.len(),
        spells = data.spells.len(),
        skills = data.skills.len(),
        units = data.units.len(),
        buildings = data.buildings.len(),
        lands = data.landscape.lands.len(),
        "game data read"
    );
    if DATA.set(data).is_err() {
        tracing::warn!("the game's data was in use before its files were read");
    }
}

/// The game's data (the built-in copy, if [`load`] has not run: in tests).
pub fn get() -> &'static GameData {
    DATA.get_or_init(built_in)
}

/// What is wrong with the data files, for the main menu: "items.toml, line 12: ...".
pub fn problem() -> Option<&'static str> {
    get().problem.as_deref()
}

/// The Ukrainian of a name or text of the files.
pub fn ukrainian(english: &str) -> Option<&'static str> {
    get().ukrainian.get(english).copied()
}

fn built_in() -> GameData {
    // A test reads the built-in copy, so it cannot be at fault in a shipped game.
    parse(BUILT_IN).unwrap_or_else(|error| {
        tracing::error!("the built-in data has a mistake: {error}");
        GameData::default()
    })
}

/// What is wrong with a file, and where.
#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error("{file}: {source}")]
    Read {
        file: &'static str,
        source: std::io::Error,
    },
    #[error("{file}, line {line}: {problem}")]
    Parse {
        file: &'static str,
        line: usize,
        problem: String,
    },
    #[error("{file}, \"{key}\": {problem}")]
    Entry {
        file: &'static str,
        key: String,
        problem: String,
    },
}

pub(super) fn wrong(file: &'static str, key: &str, problem: impl Into<String>) -> DataError {
    DataError::Entry {
        file,
        key: key.to_owned(),
        problem: problem.into(),
    }
}

fn read_files(dir: &Path) -> Result<[String; 7], DataError> {
    let mut texts: [String; 7] = Default::default();
    for (text, file) in texts.iter_mut().zip(FILES) {
        *text = std::fs::read_to_string(dir.join(file))
            .map_err(|source| DataError::Read { file, source })?;
    }
    Ok(texts)
}

/// Reads `text` as a file of `T`; a mistake is told with its line.
fn read<T: DeserializeOwned>(file: &'static str, text: &str) -> Result<T, DataError> {
    toml::from_str(text).map_err(|error| {
        let start = error.span().map_or(0, |span| span.start.min(text.len()));
        let before = &text.as_bytes()[..start];
        DataError::Parse {
            file,
            line: before.iter().filter(|&&byte| byte == b'\n').count() + 1,
            problem: error.message().replace('\n', ", "),
        }
    })
}

/// What makes no sense in how `unit` fights, if anything does.
fn fights_wrong(unit: &UnitEntry) -> Option<&'static str> {
    let strikes = unit.damage[1] > 0;
    let armor = unit.armor > MOST_ARMOR;
    let ill = unit.affliction.as_ref();
    let checks = [
        (
            unit.accuracy > 100 || ill.is_some_and(|ill| ill.chance > 100),
            "`accuracy` and `chance` go up to 100",
        ),
        (armor, "`armor` goes up to 90"),
        (
            !strikes && ill.is_none() && unit.aid.is_none(),
            "with no `damage` it needs an `affliction` or an `aid`",
        ),
        (!strikes && unit.drain.is_some(), "`drain` needs `damage`"),
        (
            ill.is_some_and(|ill| ill.kind.has_power() != (ill.power > 0)),
            "every `affliction` but paralysis, petrify and fear has a `power`, and they none",
        ),
        (
            ill.is_some_and(|ill| ill.turns[0] == 0 || ill.turns[0] > ill.turns[1]),
            "the `turns` of an `affliction` are the fewest and the most, from 1",
        ),
    ];
    (checks.into_iter()).find_map(|(wrong, problem)| wrong.then_some(problem))
}

/// The names of an entry: its key in maps and saves, and what players read.
#[derive(Debug, Clone)]
struct Names {
    key: &'static str,
    name: &'static str,
}

/// Keeps `text` for as long as the game runs, as everything read here is.
fn keep(text: &str) -> &'static str {
    Box::leak(Box::from(text))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemsFile {
    #[serde(default)]
    item: Vec<ItemEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemEntry {
    key: String,
    name: String,
    uk: String,
    price: u32,
    /// Worn: where, and what it gives.
    slot: Option<Slot>,
    gives: Option<Boost>,
    /// Used up: what it does.
    does: Option<Effect>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpellsFile {
    #[serde(default)]
    spell: Vec<SpellEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpellEntry {
    key: String,
    name: String,
    uk: String,
    level: u32,
    mana: Option<Mana>,
    learn: Option<u32>,
    cast: u32,
    price: u32,
    does: SpellEffect,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillsFile {
    #[serde(default)]
    computer_takes: Vec<String>,
    #[serde(default)]
    skill: Vec<SkillEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillEntry {
    key: String,
    name: String,
    uk: String,
    text: String,
    text_uk: String,
    does: SkillEffect,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitsFile {
    #[serde(default)]
    unit: Vec<UnitEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitEntry {
    key: String,
    name: String,
    uk: String,
    model: String,
    portrait: Option<String>,
    wide_portrait: Option<String>,
    height: f32,
    facing: f32,
    idle: Option<String>,
    run: Option<String>,
    attack: Option<String>,
    blow_at: Option<f32>,
    hit: Option<String>,
    death: Option<String>,
    #[serde(default)]
    death_effect: DeathEffect,
    health: u32,
    damage: [u32; 2],
    initiative: u32,
    reach: Reach,
    #[serde(default = "sure")]
    accuracy: u32,
    #[serde(default)]
    source: Source,
    #[serde(default)]
    twice: bool,
    drain: Option<Drain>,
    #[serde(default)]
    armor: u32,
    #[serde(default)]
    immune: Vec<Threat>,
    #[serde(default)]
    resists: Vec<Threat>,
    #[serde(default)]
    large: bool,
    experience: u32,
    worth: u32,
    gold: u32,
    upgrade: Option<String>,
    hire: Option<HireEntry>,
    #[serde(default)]
    spy: bool,
    affliction: Option<Affliction>,
    aid: Option<Aid>,
    strike: Option<String>,
    strike_uk: Option<String>,
    about: Option<String>,
    about_uk: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HireEntry {
    #[serde(rename = "as")]
    role: HireAs,
    price: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HireAs {
    Fighter,
    Hero,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildingsFile {
    #[serde(default)]
    building: Vec<BuildingEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildingEntry {
    key: String,
    name: String,
    uk: String,
    price: u32,
    needs: Option<String>,
    opens: OpensEntry,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OpensEntry {
    Spells(u32),
    Branch(String),
}

/// The data the texts of [`FILES`] hold.
fn parse(texts: [&str; 7]) -> Result<GameData, DataError> {
    let [items, spells, skills, units, buildings, lands, props] = texts;
    let mut data = GameData::default();
    data.read_items(items)?;
    data.read_spells(spells)?;
    data.read_skills(skills)?;
    data.read_units(units)?;
    data.read_buildings(buildings)?;
    data.read_landscape(lands, props)?;
    Ok(data)
}

/// The landscape of two files, for tests.
#[cfg(test)]
pub(super) fn landscape(lands: &str, props: &str) -> Result<Landscape, DataError> {
    parse(["", "", "", "", "", lands, props]).map(|data| data.landscape)
}

impl GameData {
    /// Keeps the names of entry `key` of `file`; no other of `taken` may have its key.
    fn name(
        &mut self,
        file: &'static str,
        taken: &mut Vec<&'static str>,
        [key, name, uk]: [&str; 3],
    ) -> Result<Names, DataError> {
        if key.is_empty() || name.is_empty() {
            return Err(wrong(file, key, "it needs a key and a name"));
        }
        if taken.contains(&key) {
            return Err(wrong(file, key, "two entries have this key"));
        }
        let key = keep(key);
        taken.push(key);
        let name = self.translate(file, key, name, uk)?;
        Ok(Names { key, name })
    }

    /// Keeps the English `text` of an entry with its Ukrainian `uk`.
    fn translate(
        &mut self,
        file: &'static str,
        key: &str,
        text: &str,
        uk: &str,
    ) -> Result<&'static str, DataError> {
        if let Some(&known) = self.ukrainian.get(text)
            && known != uk
        {
            let problem = format!("\"{text}\" is \"{known}\" in Ukrainian elsewhere");
            return Err(wrong(file, key, problem));
        }
        let text = keep(text);
        self.ukrainian.insert(text, keep(uk));
        Ok(text)
    }

    fn read_items(&mut self, text: &str) -> Result<(), DataError> {
        let file: ItemsFile = read(ITEMS, text)?;
        let mut taken = Vec::new();
        for entry in file.item {
            let Names { key, name } =
                self.name(ITEMS, &mut taken, [&entry.key, &entry.name, &entry.uk])?;
            let kind = match (entry.slot, entry.gives, entry.does) {
                (Some(slot), Some(boost), None) => Use::Worn(slot, boost),
                (None, None, Some(effect)) => Use::Supply(effect),
                _ => {
                    let problem = "it needs either `slot` and `gives` (worn) or `does` (used up)";
                    return Err(wrong(ITEMS, key, problem));
                }
            };
            // A battle tells supplies apart by what they do.
            let twin = |other: &&Item| other.slot().is_none() && other.kind == kind;
            if let Some(other) = self.items.iter().find(twin) {
                let problem = format!("it does exactly what \"{}\" does", other.key);
                return Err(wrong(ITEMS, key, problem));
            }
            self.items.push(Item {
                key,
                name,
                price: entry.price,
                kind,
            });
        }
        Ok(())
    }

    fn read_spells(&mut self, text: &str) -> Result<(), DataError> {
        let file: SpellsFile = read(SPELLS, text)?;
        let mut taken = Vec::new();
        for entry in file.spell {
            let Names { key, name } =
                self.name(SPELLS, &mut taken, [&entry.key, &entry.name, &entry.uk])?;
            if !(1..=TOP_LEVEL).contains(&entry.level) {
                let problem = format!("its level has to be from 1 to {TOP_LEVEL}");
                return Err(wrong(SPELLS, key, problem));
            }
            if entry.mana.is_some() != entry.learn.is_some() {
                let problem = "`mana` and `learn` go together (a neutral spell has neither)";
                return Err(wrong(SPELLS, key, problem));
            }
            let in_row = |other: &&Spell| other.level == entry.level;
            if self.spells.iter().filter(in_row).count() == spells_view::MOST_IN_ROW {
                let problem = format!(
                    "the book's window has room for {} spells of a level",
                    spells_view::MOST_IN_ROW
                );
                return Err(wrong(SPELLS, key, problem));
            }
            self.spells.push(Spell {
                key,
                name,
                level: entry.level,
                mana: entry.mana,
                learn: entry.learn.unwrap_or(0),
                cast: entry.cast,
                effect: entry.does,
                price: entry.price,
            });
        }
        Ok(())
    }

    fn read_skills(&mut self, text: &str) -> Result<(), DataError> {
        let file: SkillsFile = read(SKILLS, text)?;
        let mut taken = Vec::new();
        for entry in file.skill {
            let Names { key, name } =
                self.name(SKILLS, &mut taken, [&entry.key, &entry.name, &entry.uk])?;
            let amount = entry.does.amount().to_string();
            let told = |text: &str| text.replace("{amount}", &amount);
            let description =
                self.translate(SKILLS, key, &told(&entry.text), &told(&entry.text_uk))?;
            // One the list leaves out comes after all of it.
            let place = file.computer_takes.iter().position(|taken| taken == key);
            self.skills.push(Skill {
                key,
                name,
                description,
                does: entry.does,
                ai_place: place.unwrap_or(file.computer_takes.len()),
            });
        }
        match file
            .computer_takes
            .iter()
            .find(|key| !taken.contains(&key.as_str()))
        {
            Some(key) => Err(wrong(
                SKILLS,
                key,
                "`computer_takes` names an unknown skill",
            )),
            None => Ok(()),
        }
    }

    fn read_units(&mut self, text: &str) -> Result<(), DataError> {
        let file: UnitsFile = read(UNITS, text)?;
        let mut taken = Vec::new();
        let mut names = Vec::with_capacity(file.unit.len());
        let mut tales = Vec::with_capacity(file.unit.len());
        for entry in &file.unit {
            let wrong = |problem: &str| Err(wrong(UNITS, &entry.key, problem));
            if entry.health == 0 || entry.height <= 0.0 {
                return wrong("its health and height have to be above 0");
            }
            if entry.damage[0] > entry.damage[1] {
                return wrong("the first number of `damage` is the smaller one");
            }
            if let Some(problem) = fights_wrong(entry) {
                return wrong(problem);
            }
            if entry.wide_portrait.is_some() && !(entry.large && entry.portrait.is_some()) {
                return wrong("`wide_portrait` is for a large one that has a `portrait` too");
            }
            if entry.attack.is_some() != entry.blow_at.is_some() {
                return wrong("`attack` and `blow_at` go together");
            }
            if entry.strike.is_some() != entry.strike_uk.is_some()
                || entry.about.is_some() != entry.about_uk.is_some()
            {
                return wrong(
                    "`strike` and `about` need their Ukrainian too (`strike_uk`, `about_uk`)",
                );
            }
            let long = |text: &Option<String>| {
                let letters = text.as_deref().map_or(0, |text| text.chars().count());
                letters > fighter_window::MOST_LETTERS
            };
            if long(&entry.about) || long(&entry.about_uk) {
                let most = fighter_window::MOST_LETTERS;
                return wrong(&format!(
                    "the window that shows `about` has room for {most} letters"
                ));
            }
            names.push(self.name(UNITS, &mut taken, [&entry.key, &entry.name, &entry.uk])?);
            let mut told = |text: &Option<String>, uk: &Option<String>| {
                let both = text.as_deref().zip(uk.as_deref());
                both.map(|(text, uk)| self.translate(UNITS, &entry.key, text, uk))
                    .transpose()
            };
            tales.push((
                told(&entry.strike, &entry.strike_uk)?,
                told(&entry.about, &entry.about_uk)?,
            ));
        }
        let named = |name: &Option<String>| name.as_deref().map(keep);
        self.units = linked(
            UNITS,
            &taken,
            |index| file.unit[index].upgrade.as_deref(),
            |index, upgrade| {
                let entry = &file.unit[index];
                FigureKind {
                    key: names[index].key,
                    name: names[index].name,
                    model: keep(&entry.model),
                    idle: named(&entry.idle),
                    run: named(&entry.run),
                    attack: named(&entry.attack).zip(entry.blow_at),
                    hit: named(&entry.hit),
                    death: named(&entry.death),
                    death_effect: entry.death_effect,
                    portrait: named(&entry.portrait),
                    wide_portrait: named(&entry.wide_portrait),
                    height_tiles: entry.height,
                    facing: entry.facing,
                    health: entry.health,
                    damage: entry.damage,
                    large: entry.large,
                    initiative: entry.initiative,
                    reach: entry.reach,
                    accuracy: entry.accuracy,
                    source: entry.source,
                    twice: entry.twice,
                    drain: entry.drain,
                    armor: entry.armor,
                    immune: entry.immune.clone().leak(),
                    resists: entry.resists.clone().leak(),
                    experience: entry.experience,
                    worth: entry.worth,
                    gold: entry.gold,
                    upgrade,
                    affliction: entry.affliction,
                    aid: entry.aid,
                    spy: entry.spy,
                    strike: tales[index].0,
                    about: tales[index].1,
                }
            },
        )?;
        for (entry, &kind) in file.unit.iter().zip(&self.units) {
            let Some(HireEntry { role, price }) = entry.hire else {
                continue;
            };
            let offers = match role {
                HireAs::Fighter => &mut self.fighters,
                HireAs::Hero => &mut self.heroes,
            };
            if offers.len() == hire_view::MOST_CARDS {
                let problem = format!(
                    "the hiring window has room for {} fighters and as many heroes",
                    hire_view::MOST_CARDS
                );
                return Err(wrong(UNITS, kind.key, problem));
            }
            offers.push(Offer { kind, price });
        }
        Ok(())
    }

    /// The units have to be there already: buildings open their branches.
    fn read_landscape(&mut self, lands: &str, props: &str) -> Result<(), DataError> {
        let lands: LandsFile = read(LANDS, lands)?;
        let props: PropsFile = read(PROPS, props)?;
        let mut taken = Vec::new();
        let mut names = Vec::new();
        for land in &lands.land {
            let Names { key, name } =
                self.name(LANDS, &mut taken, [&land.key, &land.name, &land.uk])?;
            names.push((key, name));
        }
        self.landscape = Landscape::new(lands, &props, names)?;
        Ok(())
    }

    fn read_buildings(&mut self, text: &str) -> Result<(), DataError> {
        let file: BuildingsFile = read(BUILDINGS, text)?;
        let mut taken = Vec::new();
        let mut known = Vec::with_capacity(file.building.len());
        for entry in &file.building {
            let names = self.name(BUILDINGS, &mut taken, [&entry.key, &entry.name, &entry.uk])?;
            let opens = match &entry.opens {
                OpensEntry::Spells(level) if (2..=TOP_LEVEL).contains(level) => {
                    Opens::Spells(*level)
                }
                OpensEntry::Spells(_) => {
                    let problem = format!("it may open the spells of levels 2 to {TOP_LEVEL}");
                    return Err(wrong(BUILDINGS, names.key, problem));
                }
                OpensEntry::Branch(unit) => {
                    let kind = self.units.iter().find(|kind| kind.key == unit);
                    match kind {
                        Some(kind) if kind.upgrade.is_some() => Opens::Branch(kind),
                        Some(_) => {
                            let problem = format!("\"{unit}\" has no `upgrade` to open");
                            return Err(wrong(BUILDINGS, names.key, problem));
                        }
                        None => {
                            let problem = format!("no unit has the key \"{unit}\"");
                            return Err(wrong(BUILDINGS, names.key, problem));
                        }
                    }
                }
            };
            known.push((names, opens));
        }
        self.buildings = linked(
            BUILDINGS,
            &taken,
            |index| file.building[index].needs.as_deref(),
            |index, needs| {
                let (names, opens) = &known[index];
                Building {
                    key: names.key,
                    name: names.name,
                    price: file.building[index].price,
                    needs,
                    opens: *opens,
                }
            },
        )?;
        for building in &self.buildings {
            if !buildings_view::has_room(&self.buildings, building) {
                let problem = "the buildings' window has no room for it";
                return Err(wrong(BUILDINGS, building.key, problem));
            }
        }
        Ok(())
    }
}

/// Makes one `T` for each of `keys` (of the entries of `file`, in their order). An entry
/// may refer to another of the same file (`refers` gives its key), which is made before
/// it wherever it stands; entries that refer to each other in a circle are a mistake.
fn linked<'a, T>(
    file: &'static str,
    keys: &[&'static str],
    refers: impl Fn(usize) -> Option<&'a str>,
    make: impl Fn(usize, Option<&'static T>) -> T,
) -> Result<Vec<&'static T>, DataError> {
    let mut made: Vec<Option<&'static T>> = vec![None; keys.len()];
    loop {
        let mut waiting = None;
        let mut progress = false;
        for index in 0..keys.len() {
            if made[index].is_some() {
                continue;
            }
            let other = match refers(index) {
                None => None,
                Some(name) => {
                    let Some(at) = keys.iter().position(|key| *key == name) else {
                        let problem = format!("no entry has the key \"{name}\"");
                        return Err(wrong(file, keys[index], problem));
                    };
                    if made[at].is_none() {
                        waiting = Some(index);
                        continue;
                    }
                    made[at]
                }
            };
            made[index] = Some(Box::leak(Box::new(make(index, other))));
            progress = true;
        }
        match waiting {
            None => return Ok(made.into_iter().flatten().collect()),
            Some(index) if !progress => {
                let problem = "it refers to itself, through others or straight";
                return Err(wrong(file, keys[index], problem));
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEM: &str = "[[item]]\nkey = \"stick\"\nname = \"Stick\"\nuk = \"Палиця\"\n\
                        price = 5\nslot = \"weapon\"\ngives = { strength = 1 }\n";
    const UNIT: &str = "[[unit]]\nkey = \"KEY\"\nname = \"Unit KEY\"\nuk = \"KEY\"\n\
                        model = \"KEY.fbx\"\nheight = 0.85\nfacing = 0.0\nhealth = 100\n\
                        damage = [18, 28]\ninitiative = 50\nreach = \"melee\"\n\
                        experience = 100\nworth = 35\ngold = 30\n";
    const BUILDING: &str = "[[building]]\nkey = \"KEY\"\nname = \"House KEY\"\nuk = \"KEY\"\n\
                            price = 300\nopens = { spells = 2 }\n";

    fn unit(key: &str, more: &str) -> String {
        UNIT.replace("KEY", key) + more + "\n"
    }

    fn building(key: &str, more: &str) -> String {
        BUILDING.replace("KEY", key) + more + "\n"
    }

    /// What is wrong once `text` stands for `file` (and nothing for the others).
    fn mistake(file: &str, text: &str) -> String {
        let texts = FILES.map(|name| if name == file { text } else { "" });
        parse(texts).expect_err("a mistake").to_string()
    }

    /// The files the game ships, as it reads them.
    fn shipped() -> GameData {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data");
        let texts = read_files(&dir).expect("the shipped files");
        parse(texts.each_ref().map(String::as_str)).unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn what_is_told_of_a_unit_comes_in_both_languages_or_not_at_all() {
        let more = "strike = \"Fists\"\nstrike_uk = \"Кулаки\"\nabout = \"Strong.\"\n\
                    about_uk = \"Дужий.\"";
        let data = parse(
            FILES
                .map(|name| {
                    if name == UNITS {
                        unit("a", more) + &unit("b", "")
                    } else {
                        String::new()
                    }
                })
                .each_ref()
                .map(String::as_str),
        )
        .expect("two units");
        let told: Vec<_> = (data.units.iter())
            .map(|kind| (kind.strike, kind.about))
            .collect();
        assert_eq!(told, [(Some("Fists"), Some("Strong.")), (None, None)]);
        assert_eq!(data.ukrainian.get("Fists"), Some(&"Кулаки"));
        assert!(mistake(UNITS, &unit("a", "about = \"Strong.\"")).contains("about_uk"));
        let long = "о".repeat(fighter_window::MOST_LETTERS + 1);
        let more = format!("about = \"Strong.\"\nabout_uk = \"{long}\"");
        assert!(mistake(UNITS, &unit("a", &more)).contains("room"));
    }

    #[test]
    fn the_shipped_files_read_and_hold_a_playable_game() {
        let data = shipped();
        for slot in [Slot::Weapon, Slot::Armor, Slot::Amulet] {
            assert!(
                data.items.iter().any(|item| item.slot() == Some(slot)),
                "{slot:?}"
            );
        }
        // More skills than one level offers, so that there is a choice.
        assert!(data.skills.len() > super::super::skills::OFFERED);
        for skill in &data.skills {
            assert!(
                skill.description.contains(char::is_numeric) && !skill.description.contains('{'),
                "\"{}\" tells its number: {}",
                skill.key,
                skill.description
            );
        }
        for spell in &data.spells {
            assert!(spell.cast > 0 && spell.price > 0, "{}", spell.key);
            let mut opened = data.buildings.iter().map(|one| one.spell_level());
            assert!(
                spell.level == 1 || opened.any(|level| level == Some(spell.level)),
                "a building opens {}",
                spell.key
            );
        }
        for (english, ukrainian) in &data.ukrainian {
            assert!(!ukrainian.is_empty(), "{english}");
        }
    }

    #[test]
    fn the_shipped_units_have_their_models_and_pictures() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let file: UnitsFile = read(UNITS, include_str!("../../../assets/data/units.toml"))
            .unwrap_or_else(|error| panic!("{error}"));
        for unit in &file.unit {
            assert!(assets.join(&unit.model).is_file(), "{}", unit.model);
            for (picture, shape) in [
                (&unit.portrait, 7.0 / 8.0),
                (&unit.wide_portrait, 7.0 / 4.0),
            ] {
                let Some(picture) = picture else { continue };
                let image = crate::engine::assets::load_rgba(&assets.join(picture))
                    .unwrap_or_else(|error| panic!("{error}"));
                let drawn = image.width as f32 / image.height as f32;
                assert!((drawn / shape - 1.0).abs() < 0.01, "{picture}: {drawn}");
            }
        }
    }

    #[test]
    fn the_example_unit_in_the_file_is_one() {
        let example: String = include_str!("../../../assets/data/units.toml")
            .lines()
            .skip_while(|line| *line != "# [[unit]]")
            .take_while(|line| line.starts_with('#'))
            .map(|line| line.strip_prefix("# ").unwrap_or("").to_owned() + "\n")
            .collect();
        let file: UnitsFile = read(UNITS, &example).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(file.unit.len(), 1);
        assert!(file.unit[0].affliction.is_some() && file.unit[0].hire.is_some());
    }

    #[test]
    fn a_mistake_is_told_with_its_file_and_line() {
        assert_eq!(
            mistake(ITEMS, &ITEM.replace("strength", "strenght")),
            "items.toml, line 7: unknown variant `strenght`, expected one of `strength`, \
             `health`, `armor`, `initiative`, `steps`, `leadership`"
        );
        // A second entry: lines are counted through the whole file.
        let two = ITEM.to_owned() + &ITEM.replace("stick", "club").replace("price", "prize");
        assert!(
            mistake(ITEMS, &two).starts_with("items.toml, line 12: unknown field `prize`"),
            "{}",
            mistake(ITEMS, &two)
        );
        let short = ITEM.replace("price = 5\n", "");
        assert!(mistake(ITEMS, &short).ends_with("missing field `price`"));
        assert!(mistake(SPELLS, "level = ").starts_with("spells.toml, line 1: "));
    }

    #[test]
    fn an_entry_that_makes_no_sense_is_told_by_its_key() {
        let twice = ITEM.repeat(2);
        assert_eq!(
            mistake(ITEMS, &twice),
            "items.toml, \"stick\": two entries have this key"
        );
        let nothing = ITEM.replace("slot = \"weapon\"\n", "");
        assert!(mistake(ITEMS, &nothing).starts_with("items.toml, \"stick\": it needs either"));
        let supply = "[[item]]\nkey = \"KEY\"\nname = \"KEY\"\nuk = \"KEY\"\nprice = 1\n\
                      does = \"bind\"\n";
        let same = supply.replace("KEY", "net") + &supply.replace("KEY", "rope");
        assert_eq!(
            mistake(ITEMS, &same),
            "items.toml, \"rope\": it does exactly what \"net\" does"
        );
        let other_uk = ITEM.to_owned()
            + &ITEM
                .replace("\"stick\"", "\"club\"")
                .replace("Палиця", "Кий");
        assert!(mistake(ITEMS, &other_uk).contains("is \"Палиця\" in Ukrainian elsewhere"));

        let spell = "[[spell]]\nkey = \"spark\"\nname = \"Spark\"\nuk = \"Іскра\"\nlevel = 3\n\
                     cast = 5\nprice = 50\ndoes = { strike = 5 }\n";
        assert!(mistake(SPELLS, spell).contains("from 1 to 2"));
        let unpaid = spell.replace("level = 3", "level = 1\nmana = \"dawn\"");
        assert!(mistake(SPELLS, &unpaid).contains("go together"));
        let many: String = (0..=spells_view::MOST_IN_ROW)
            .map(|index| {
                spell
                    .replace("level = 3", "level = 1")
                    .replace("\"spark\"", &format!("\"spark {index}\""))
            })
            .collect();
        assert!(mistake(SPELLS, &many).contains("room for 5 spells of a level"));

        assert!(mistake(SKILLS, "computer_takes = [\"flight\"]").contains("unknown skill"));
        assert!(mistake(UNITS, &unit("a", "attack = \"Attack\"")).contains("go together"));
        let odd = unit("a", "").replace("[18, 28]", "[28, 18]");
        assert!(mistake(UNITS, &odd).contains("the smaller one"));
        for (more, told) in [
            ("accuracy = 101", "go up to 100"),
            ("armor = 95", "goes up to 90"),
            ("affliction = { kind = \"poison\" }", "has a `power`"),
            (
                "affliction = { kind = \"fear\", power = 5 }",
                "has a `power`",
            ),
            (
                "affliction = { kind = \"petrify\", turns = [3, 1] }",
                "the fewest and the most",
            ),
            ("immune = [\"frost\"]", "neither what attacks are made of"),
        ] {
            let problem = mistake(UNITS, &unit("a", more));
            assert!(problem.contains(told), "{problem}");
        }
        let harmless = unit("a", "").replace("[18, 28]", "[0, 0]");
        assert!(mistake(UNITS, &harmless).contains("needs an `affliction` or an `aid`"));
        let hired = "hire = { as = \"hero\", price = 10 }";
        let heroes: String = ["a", "b", "c", "d"].map(|key| unit(key, hired)).concat();
        assert!(mistake(UNITS, &heroes).contains("room for 3 fighters"));
        let dim = building("a", "").replace("spells = 2", "spells = 1");
        assert!(mistake(BUILDINGS, &dim).contains("levels 2 to 2"));
    }

    #[test]
    fn a_unit_may_do_all_the_rules_know() {
        use super::super::battle::Ill;
        let more = "accuracy = 80\nsource = \"fire\"\ntwice = true\narmor = 20\n\
                    immune = [\"death\", \"fear\"]\nresists = [\"mind\"]\n\
                    drain = { percent = 50, shared = true }\n\
                    affliction = { kind = \"frostbite\", power = 4, turns = [2, 4] }";
        let aids = [
            "{ heal = 30 }",
            "{ heal_all = 20 }",
            "\"cure\"",
            "{ revive = 50 }",
            "{ war_cry = { percent = 25, turns = 2 } }",
            "\"urge\"",
            "{ protect = \"fire\" }",
        ];
        for aid in aids {
            let text = unit("a", &format!("{more}\naid = {aid}"));
            let data = parse(["", "", "", &text, "", "", ""]).unwrap_or_else(|error| {
                panic!("{aid}: {error}");
            });
            let kind = data.units[0];
            assert!(kind.aid.is_some() && kind.twice && kind.drain.is_some());
            assert_eq!((kind.accuracy, kind.armor), (80, 20));
            assert_eq!(kind.source, Source::Fire);
            assert_eq!(
                kind.immune,
                [Threat::Of(Source::Death), Threat::An(Ill::Fear)]
            );
            assert_eq!(kind.resists, [Threat::Of(Source::Mind)]);
        }
    }

    #[test]
    fn entries_refer_to_each_other_wherever_they_stand() {
        // The first of a branch before the next, and a building before the one it needs.
        let units = unit("squire", "upgrade = \"knight\"") + &unit("knight", "");
        let opens = "opens = { branch = \"squire\" }";
        let hall = building("hall", "needs = \"tower\"").replace("opens = { spells = 2 }", opens);
        let buildings = hall + &building("tower", "");
        let data = parse(["", "", "", &units, &buildings, "", ""]).unwrap_or_else(|error| {
            panic!("{error}");
        });
        let keys: Vec<&str> = data.units.iter().map(|kind| kind.key).collect();
        assert_eq!(keys, ["squire", "knight"], "in the file's order");
        let grown = data.units[0].upgrade.expect("the next of its branch");
        assert!(std::ptr::eq(grown, data.units[1]), "each has one address");
        assert_eq!(data.buildings[0].needs, Some(data.buildings[1]));
        let opened = data.buildings[0].branch().expect("a branch");
        assert!(std::ptr::eq(opened, data.units[0]));

        assert_eq!(
            mistake(UNITS, &unit("squire", "upgrade = \"kngiht\"")),
            "units.toml, \"squire\": no entry has the key \"kngiht\""
        );
        let circle = unit("a", "upgrade = \"b\"") + &unit("b", "upgrade = \"a\"");
        assert!(mistake(UNITS, &circle).contains("refers to itself"));
        let itself = building("a", "needs = \"a\"");
        assert!(mistake(BUILDINGS, &itself).contains("refers to itself"));
        let lost =
            parse(["", "", "", &unit("squire", ""), &buildings, "", ""]).expect_err("no branch");
        assert!(lost.to_string().contains("no `upgrade` to open"), "{lost}");
        let nobody = parse(["", "", "", "", &buildings, "", ""]).expect_err("no unit");
        assert!(nobody.to_string().contains("no unit has the key"));
    }

    #[test]
    fn a_missing_file_is_told_by_name() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nowhere");
        let error = read_files(&dir).expect_err("no such folder").to_string();
        assert!(error.starts_with("items.toml: "), "{error}");
    }

    #[test]
    fn the_same_effects_of_several_skills_add_up() {
        let skill = |key: &str, percent: u32| {
            format!(
                "[[skill]]\nkey = \"{key}\"\nname = \"{key}\"\nuk = \"{key}\"\n\
                 text = \"+{{amount}}%\"\ntext_uk = \"+{{amount}}%\"\n\
                 does = {{ hero_health = {percent} }}\n"
            )
        };
        let skills = skill("tough", 15) + &skill("tougher", 10);
        let data =
            parse(["", "", &skills, "", "", "", ""]).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(data.skills[1].description, "+10%");
        let known: Vec<&Skill> = data.skills.iter().collect();
        assert_eq!(super::super::skills::hero_health(200, &known), 250);
    }
}
