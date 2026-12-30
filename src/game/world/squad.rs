//! A squad (see docs/design.md): the figure on the map leads it, and the units it leads
//! stand with it in a grid of two lines of three places. The front line fights hand to
//! hand, the back line shoots or supports. The three places of a line are its lanes,
//! top to bottom as the battle and squad screens show them; a large creature fills its
//! lane in both lines.
//!
//! How many fighters a leader leads, itself included, is its leadership: it starts at
//! [`START_LEADERSHIP`] and grows by one with each of the leader's levels and each the
//! items it wears give (see [`super::items`]), up to [`MOST_LEADERSHIP`]. A large
//! creature counts two (a default that docs/design.md marks to confirm). A spy leads
//! nobody: its leadership stays 1, itself (see docs/design.md "Spies").
//!
//! Places are written as the line and the lane: "front top", "back middle"... (a large
//! creature's line does not matter).
//!
//! A [`Garrison`] is the same grid in a city, with nobody leading it: only its places
//! limit it. A hero standing in the city trades fighters with it (see [`transfer`]).

use super::experience::{self, Branches, Growth, Rank};
use super::figure::{self, FigureKind};

/// Places in a line.
pub const LANES: usize = 3;
/// A leader's leadership at its first level, and the most it grows to.
pub const START_LEADERSHIP: u32 = 3;
pub const MOST_LEADERSHIP: u32 = 6;
const LANE_NAMES: [&str; LANES] = ["top", "middle", "bottom"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Line {
    Front,
    Back,
}

/// A place in the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    pub line: Line,
    /// 0 to [`LANES`] - 1, top to bottom.
    pub lane: usize,
}

impl Cell {
    /// Where a leader stands unless told otherwise.
    pub const FRONT_MIDDLE: Self = Self {
        line: Line::Front,
        lane: 1,
    };

    /// Every place, the front line first, each line top to bottom.
    pub fn all() -> [Self; 2 * LANES] {
        std::array::from_fn(|index| Self {
            line: if index < LANES {
                Line::Front
            } else {
                Line::Back
            },
            lane: index % LANES,
        })
    }

    /// The place's position in [`Self::all`].
    pub fn index(self) -> usize {
        match self.line {
            Line::Front => self.lane,
            Line::Back => LANES + self.lane,
        }
    }

    /// Reads "front top", "back middle"... (case and extra spaces do not matter).
    pub fn parse(text: &str) -> Option<Self> {
        let words: Vec<String> = text
            .split_whitespace()
            .map(str::to_ascii_lowercase)
            .collect();
        let [line, lane] = words.as_slice() else {
            return None;
        };
        let line = match line.as_str() {
            "front" => Line::Front,
            "back" => Line::Back,
            _ => return None,
        };
        let lane = LANE_NAMES.iter().position(|name| name == lane)?;
        Some(Self { line, lane })
    }

    /// The name [`Self::parse`] reads.
    pub fn name(self) -> String {
        let line = match self.line {
            Line::Front => "front",
            Line::Back => "back",
        };
        format!("{line} {}", LANE_NAMES[self.lane])
    }

    fn valid(self) -> bool {
        self.lane < LANES
    }
}

/// Who stands in a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Member {
    /// The figure on the map.
    Leader,
    /// An index into [`Squad::units`].
    Unit(usize),
}

/// A unit the leader leads.
#[derive(Debug, Clone)]
pub struct Unit {
    pub kind: &'static FigureKind,
    pub health: u32,
    pub rank: Rank,
    /// A large creature's line is always the front: it fills both.
    cell: Cell,
}

impl Unit {
    pub fn cell(&self) -> Cell {
        self.cell
    }

    /// Its health when whole, at its level.
    pub fn max_health(&self) -> u32 {
        experience::at_level(self.kind.health, self.rank.level)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SquadError {
    #[error("`{0}` is not a place in a squad")]
    BadCell(String),
    #[error("the place {0} is taken")]
    Taken(String),
    #[error("the squad would need leadership {needed}, its leader has {leadership}")]
    Leadership { needed: u32, leadership: u32 },
    #[error("the leader stays with its squad")]
    LeaderStays,
    #[error("the garrison would need {needed} places, it has {places}")]
    Places { needed: u32, places: u32 },
}

#[derive(Debug, Clone)]
pub struct Squad {
    leader: Cell,
    leader_large: bool,
    units: Vec<Unit>,
    leadership: u32,
    /// The leader's level and the leadership its items give, which the leadership
    /// follows.
    level: u32,
    extra: u32,
    /// A spy's squad: it leads nobody, whatever its level and items.
    alone: bool,
}

impl Squad {
    /// A leader of kind `leader` standing at `cell`, leading nobody yet (a spy never
    /// leads anyone).
    pub fn new(leader: &FigureKind, cell: Cell) -> Self {
        let alone = figure::is_spy(leader);
        Self {
            leader: placed(cell, leader.large),
            leader_large: leader.large,
            units: Vec::new(),
            leadership: if alone { 1 } else { START_LEADERSHIP },
            level: 1,
            extra: 0,
            alone,
        }
    }

    pub fn leader_cell(&self) -> Cell {
        self.leader
    }

    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// After a battle: each unit's health and the experience it gained (in
    /// [`Self::units`] order; missing ones keep theirs). A unit that grows (a level or
    /// the next kind of its branch, if `branches` has it open) is healed whole; the units
    /// that fell leave the squad. Returns what each unit grew into, in the order before
    /// the fallen left.
    pub fn after_battle(&mut self, results: &[(u32, u32)], branches: Branches) -> Vec<Growth> {
        units_after_battle(&mut self.units, results, branches)
    }

    /// The unit at `index` gains `points` of experience out of battle (a training
    /// camp's, see [`super::training`]), growing along `branches` as after a battle and
    /// healed whole if it grows. `None` for no such unit.
    pub fn gain(&mut self, index: usize, points: u32, branches: Branches) -> Option<Growth> {
        let unit = self.units.get_mut(index)?;
        let (kind, growth) = experience::gain(unit.kind, &mut unit.rank, points, branches);
        unit.kind = kind;
        if growth.grew() {
            unit.health = unit.max_health();
        }
        Some(growth)
    }

    /// Each wounded unit regains `percent` of its whole health (at least 1), never
    /// above whole.
    pub fn rest(&mut self, percent: u32) {
        rest_units(&mut self.units, percent);
    }

    /// The unit at `index` regains up to `amount` health, never above whole; returns
    /// what it regained (0 for no such unit).
    pub fn heal(&mut self, index: usize, amount: u32) -> u32 {
        let Some(unit) = self.units.get_mut(index) else {
            return 0;
        };
        let healed = amount.min(unit.max_health().saturating_sub(unit.health));
        unit.health += healed;
        healed
    }

    /// Each unit loses up to `damage` health, never below 1 (a spell's, see
    /// [`super::spells`]); returns the health they lost together.
    pub fn wound(&mut self, damage: u32) -> u32 {
        self.units
            .iter_mut()
            .map(|unit| {
                let lost = damage.min(unit.health.saturating_sub(1));
                unit.health -= lost;
                lost
            })
            .sum()
    }

    /// Each unit loses `percent` of its whole health (at least 1), never below 1 (a
    /// spy's poison, see [`super::spy`]); returns the health they lost together.
    pub fn sap(&mut self, percent: u32) -> u32 {
        sap_units(&mut self.units, percent)
    }

    /// Each unit regains up to `amount` health, never above whole; returns what they
    /// regained together.
    pub fn heal_all(&mut self, amount: u32) -> u32 {
        (0..self.units.len())
            .map(|index| self.heal(index, amount))
            .sum()
    }

    pub fn leadership(&self) -> u32 {
        self.leadership
    }

    /// The leader reached `level`: its leadership follows.
    pub fn set_leader_level(&mut self, level: u32) {
        self.level = level.max(1);
        self.leadership = self.leadership_with(self.extra);
    }

    /// The leader's items give `extra` leadership: its leadership follows.
    pub fn set_extra_leadership(&mut self, extra: u32) {
        self.extra = extra;
        self.leadership = self.leadership_with(extra);
    }

    /// The leadership the leader would have at its level with items giving `extra`.
    pub fn leadership_with(&self, extra: u32) -> u32 {
        if self.alone {
            return 1;
        }
        let grown = START_LEADERSHIP + self.level - 1 + extra;
        grown.min(MOST_LEADERSHIP)
    }

    /// The leadership the squad takes up, the leader included.
    pub fn used(&self) -> u32 {
        cost(self.leader_large)
            + self
                .units
                .iter()
                .map(|unit| cost(unit.kind.large))
                .sum::<u32>()
    }

    /// Who stands in `cell` (a large creature stands in both of its lane's places).
    pub fn at(&self, cell: Cell) -> Option<Member> {
        if covers(self.leader, self.leader_large, cell) {
            return Some(Member::Leader);
        }
        self.units
            .iter()
            .position(|unit| covers(unit.cell, unit.kind.large, cell))
            .map(Member::Unit)
    }

    /// Whether `member` fills both places of its lane.
    pub fn is_large(&self, member: Member) -> bool {
        match member {
            Member::Leader => self.leader_large,
            Member::Unit(index) => self.units.get(index).is_some_and(|unit| unit.kind.large),
        }
    }

    /// Like [`Self::add_ranked`], at the first level.
    #[cfg(test)]
    pub fn add(
        &mut self,
        kind: &'static FigureKind,
        health: u32,
        cell: Cell,
    ) -> Result<(), SquadError> {
        self.add_ranked(kind, Rank::FIRST, health, cell)
    }

    /// Whether a unit of `kind` may join at `cell`: the place is free (both of its
    /// lane's places for a large creature) and the leadership allows. `Ok` holds the
    /// place it would take (a large creature's is its lane's front).
    pub fn room_for(&self, kind: &FigureKind, cell: Cell) -> Result<Cell, SquadError> {
        let cell = free_place(cell, kind.large, |cell| self.at(cell).is_some())?;
        let needed = self.used() + cost(kind.large);
        if needed > self.leadership {
            return Err(SquadError::Leadership {
                needed,
                leadership: self.leadership,
            });
        }
        Ok(cell)
    }

    /// Adds a unit of `kind` at `rank` with `health` (at most whole at its level) at
    /// `cell`, if the place is free (both of its lane's places for a large creature) and
    /// the leadership allows.
    pub fn add_ranked(
        &mut self,
        kind: &'static FigureKind,
        rank: Rank,
        health: u32,
        cell: Cell,
    ) -> Result<(), SquadError> {
        let cell = self.room_for(kind, cell)?;
        let rank = Rank::new(rank.level, rank.experience);
        self.units.push(Unit {
            kind,
            health: health.min(experience::at_level(kind.health, rank.level)),
            rank,
            cell,
        });
        Ok(())
    }

    /// Like [`Self::add_ranked`], the unit's kind and place given by name (a map's or a
    /// save's), its health and rank a save's (whole, at the first level, if `None`).
    pub fn add_named(
        &mut self,
        kind: &str,
        cell: &str,
        saved: Option<(u32, Rank)>,
    ) -> Result<(), String> {
        let kind = figure::kind_named(kind).ok_or_else(|| format!("unknown kind `{kind}`"))?;
        let cell = Cell::parse(cell).ok_or_else(|| SquadError::BadCell(cell.into()).to_string())?;
        let (health, rank) = saved.unwrap_or((u32::MAX, Rank::FIRST));
        self.add_ranked(kind, rank, health, cell)
            .map_err(|error| error.to_string())
    }

    /// Moves whoever stands in `from` to `to`, and whoever stood there to `from`. With a
    /// large creature on either side the two lanes trade places whole (both lines), so
    /// that a large creature always fills its lane; a move within one lane then does
    /// nothing. Returns whether anything moved.
    pub fn swap(&mut self, from: Cell, to: Cell) -> bool {
        let places = std::iter::once((&mut self.leader, self.leader_large))
            .chain(
                self.units
                    .iter_mut()
                    .map(|unit| (&mut unit.cell, unit.kind.large)),
            )
            .collect();
        swap_places(places, from, to)
    }
}

/// Which grid of the garrison screen a place is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grid {
    Squad,
    Garrison,
}

/// The fighters a city keeps: a squad's grid with nobody leading it. Its places limit
/// it: a city's level opens some of them (a large creature takes 2), the capital's
/// garrison has them all.
#[derive(Debug, Clone)]
pub struct Garrison {
    units: Vec<Unit>,
    places: u32,
}

impl Default for Garrison {
    /// An empty garrison with all its places.
    fn default() -> Self {
        Self::with_places(2 * LANES as u32)
    }
}

impl Garrison {
    /// An empty garrison with `places` open.
    pub fn with_places(places: u32) -> Self {
        Self {
            units: Vec::new(),
            places,
        }
    }

    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// The places open, and those its fighters take (a large creature 2).
    pub fn places(&self) -> u32 {
        self.places
    }

    pub fn used(&self) -> u32 {
        self.units.iter().map(|unit| cost(unit.kind.large)).sum()
    }

    /// The city grew: more places open.
    pub fn set_places(&mut self, places: u32) {
        self.places = places;
    }

    /// Like [`Squad::after_battle`], for the garrison's units.
    pub fn after_battle(&mut self, results: &[(u32, u32)], branches: Branches) -> Vec<Growth> {
        units_after_battle(&mut self.units, results, branches)
    }

    /// Like [`Squad::rest`], for the garrison's units.
    pub fn rest(&mut self, percent: u32) {
        rest_units(&mut self.units, percent);
    }

    /// Like [`Squad::sap`], for the garrison's units.
    pub fn sap(&mut self, percent: u32) -> u32 {
        sap_units(&mut self.units, percent)
    }

    /// Who stands in `cell`, an index into [`Self::units`] (a large creature stands in
    /// both of its lane's places).
    pub fn at(&self, cell: Cell) -> Option<usize> {
        self.units
            .iter()
            .position(|unit| covers(unit.cell, unit.kind.large, cell))
    }

    /// Whether a unit of `kind` may join at `cell`: the place is free (both of its
    /// lane's places for a large creature) and the garrison has a place open for it.
    /// `Ok` holds the place it would take (a large creature's is its lane's front).
    pub fn room_for(&self, kind: &FigureKind, cell: Cell) -> Result<Cell, SquadError> {
        let cell = free_place(cell, kind.large, |cell| self.at(cell).is_some())?;
        let needed = self.used() + cost(kind.large);
        if needed > self.places {
            return Err(SquadError::Places {
                needed,
                places: self.places,
            });
        }
        Ok(cell)
    }

    /// Adds a unit of `kind` at `rank` with `health` (at most whole at its level) at
    /// `cell`, if the place is free (both of its lane's places for a large creature)
    /// and the garrison has a place open for it.
    pub fn add_ranked(
        &mut self,
        kind: &'static FigureKind,
        rank: Rank,
        health: u32,
        cell: Cell,
    ) -> Result<(), SquadError> {
        let cell = self.room_for(kind, cell)?;
        let rank = Rank::new(rank.level, rank.experience);
        self.units.push(Unit {
            kind,
            health: health.min(experience::at_level(kind.health, rank.level)),
            rank,
            cell,
        });
        Ok(())
    }

    /// Like [`Self::add_ranked`], the unit's kind and place given by name (a map's or a
    /// save's), its health and rank a save's (whole, at the first level, if `None`).
    pub fn add_named(
        &mut self,
        kind: &str,
        cell: &str,
        saved: Option<(u32, Rank)>,
    ) -> Result<(), String> {
        let kind = figure::kind_named(kind).ok_or_else(|| format!("unknown kind `{kind}`"))?;
        let cell = Cell::parse(cell).ok_or_else(|| SquadError::BadCell(cell.into()).to_string())?;
        let (health, rank) = saved.unwrap_or((u32::MAX, Rank::FIRST));
        self.add_ranked(kind, rank, health, cell)
            .map_err(|error| error.to_string())
    }

    /// Like [`Squad::swap`], within the garrison.
    pub fn swap(&mut self, from: Cell, to: Cell) -> bool {
        let places = self
            .units
            .iter_mut()
            .map(|unit| (&mut unit.cell, unit.kind.large))
            .collect();
        swap_places(places, from, to)
    }
}

/// Moves the fighter in `from` to `to` on the garrison screen, `squad` standing in the
/// city that keeps `garrison`. Within one grid it is [`Squad::swap`] or
/// [`Garrison::swap`]. Across them, whoever stood in `to` takes `from`'s place; with a
/// large creature on either side the two lanes trade whole, each fighter keeping its
/// line. The leader never leaves its squad, the squad may not end up needing more
/// leadership than its leader has, nor the garrison more places than it has open.
/// Returns whether anything moved.
pub fn transfer(
    squad: &mut Squad,
    garrison: &mut Garrison,
    (from_grid, from): (Grid, Cell),
    (to_grid, to): (Grid, Cell),
) -> Result<bool, SquadError> {
    if !from.valid() || !to.valid() {
        return Ok(false);
    }
    if from_grid == to_grid {
        return Ok(match from_grid {
            Grid::Squad => squad.swap(from, to),
            Grid::Garrison => garrison.swap(from, to),
        });
    }
    // The fighter in a place: whether it is large, and whether it is the leader.
    let occupant = |grid: Grid, cell: Cell| match grid {
        Grid::Squad => squad
            .at(cell)
            .map(|member| (squad.is_large(member), member == Member::Leader)),
        Grid::Garrison => garrison
            .at(cell)
            .map(|index| (garrison.units[index].kind.large, false)),
    };
    let Some((moving_large, moving_leader)) = occupant(from_grid, from) else {
        return Ok(false);
    };
    let there = occupant(to_grid, to);
    if moving_leader || there.is_some_and(|(_, leader)| leader) {
        return Err(SquadError::LeaderStays);
    }
    let lanes = moving_large || there.is_some_and(|(large, _)| large);
    let (in_squad, in_garrison) = match from_grid {
        Grid::Squad => (from, to),
        Grid::Garrison => (to, from),
    };
    // What trades: the two places, or their whole lanes.
    let trades = |kept: Cell, large: bool, place: Cell| {
        if lanes {
            kept.lane == place.lane
        } else {
            covers(kept, large, place)
        }
    };
    if lanes && squad.leader.lane == in_squad.lane {
        return Err(SquadError::LeaderStays);
    }
    let leaving: u32 = squad
        .units
        .iter()
        .filter(|unit| trades(unit.cell, unit.kind.large, in_squad))
        .map(|unit| cost(unit.kind.large))
        .sum();
    let coming: u32 = garrison
        .units
        .iter()
        .filter(|unit| trades(unit.cell, unit.kind.large, in_garrison))
        .map(|unit| cost(unit.kind.large))
        .sum();
    let needed = squad.used() - leaving + coming;
    if coming > leaving && needed > squad.leadership {
        return Err(SquadError::Leadership {
            needed,
            leadership: squad.leadership,
        });
    }
    let needed = garrison.used() - coming + leaving;
    if leaving > coming && needed > garrison.places {
        return Err(SquadError::Places {
            needed,
            places: garrison.places,
        });
    }
    // Where a fighter lands on the other side: the other lane, its line kept, or the
    // other place.
    let landing = |kept: Cell, place: Cell| {
        if lanes {
            Cell {
                line: kept.line,
                lane: place.lane,
            }
        } else {
            place
        }
    };
    let (to_garrison, stay): (Vec<Unit>, Vec<Unit>) = std::mem::take(&mut squad.units)
        .into_iter()
        .partition(|unit| trades(unit.cell, unit.kind.large, in_squad));
    squad.units = stay;
    let (to_squad, stay): (Vec<Unit>, Vec<Unit>) = std::mem::take(&mut garrison.units)
        .into_iter()
        .partition(|unit| trades(unit.cell, unit.kind.large, in_garrison));
    garrison.units = stay;
    for mut unit in to_squad {
        unit.cell = landing(unit.cell, in_squad);
        squad.units.push(unit);
    }
    for mut unit in to_garrison {
        unit.cell = landing(unit.cell, in_garrison);
        garrison.units.push(unit);
    }
    Ok(true)
}

/// Moves whoever stands in `from` to `to` among `places` (each fighter's kept place and
/// whether it is large), and whoever stood there to `from`; with a large creature on
/// either side the two lanes trade whole. Returns whether anything moved.
fn swap_places(mut places: Vec<(&mut Cell, bool)>, from: Cell, to: Cell) -> bool {
    if !from.valid() || !to.valid() || from == to {
        return false;
    }
    let find = |places: &[(&mut Cell, bool)], cell: Cell| {
        places
            .iter()
            .position(|(kept, large)| covers(**kept, *large, cell))
    };
    let Some(moving) = find(&places, from) else {
        return false;
    };
    let there = find(&places, to);
    let large = places[moving].1 || there.is_some_and(|index| places[index].1);
    if large {
        if from.lane == to.lane {
            return false;
        }
        for (cell, _) in &mut places {
            if cell.lane == from.lane {
                cell.lane = to.lane;
            } else if cell.lane == to.lane {
                cell.lane = from.lane;
            }
        }
        return true;
    }
    *places[moving].0 = to;
    if let Some(index) = there {
        *places[index].0 = from;
    }
    true
}

/// Units after a battle: each `(health, experience gained)` of `results` (in the units'
/// order) applied, growing those whose experience fills up along `branches` (and healing
/// them whole), the fallen taken out. Returns how each grew.
fn units_after_battle(
    units: &mut Vec<Unit>,
    results: &[(u32, u32)],
    branches: Branches,
) -> Vec<Growth> {
    let mut growths = Vec::with_capacity(units.len());
    for (unit, &(health, points)) in units.iter_mut().zip(results) {
        unit.health = health.min(unit.max_health());
        let mut growth = Growth::Same;
        if unit.health > 0 {
            let (kind, grown) = experience::gain(unit.kind, &mut unit.rank, points, branches);
            unit.kind = kind;
            growth = grown;
            if growth.grew() {
                unit.health = unit.max_health();
            }
        }
        growths.push(growth);
    }
    units.retain(|unit| unit.health > 0);
    growths
}

/// Each wounded unit regains `percent` of its whole health (at least 1), never above
/// whole.
fn rest_units(units: &mut [Unit], percent: u32) {
    for unit in units {
        let whole = unit.max_health();
        let regained = (u64::from(whole) * u64::from(percent) / 100).max(1) as u32;
        unit.health = unit.health.saturating_add(regained).min(whole);
    }
}

fn sap_units(units: &mut [Unit], percent: u32) -> u32 {
    units
        .iter_mut()
        .map(|unit| {
            let lost = sapped(unit.health, unit.max_health(), percent);
            unit.health -= lost;
            lost
        })
        .sum()
}

/// What `percent` of `whole` health takes from `health` (at least 1), leaving at least
/// 1: a spy's poison weakens, it does not kill.
pub fn sapped(health: u32, whole: u32, percent: u32) -> u32 {
    let share = (u64::from(whole) * u64::from(percent) / 100).max(1) as u32;
    share.min(health.saturating_sub(1))
}

/// The places a fighter kept at `cell` fills: its lane's both for a large creature.
fn lane_places(cell: Cell, large: bool) -> Vec<Cell> {
    if large {
        vec![
            Cell {
                line: Line::Front,
                lane: cell.lane,
            },
            Cell {
                line: Line::Back,
                lane: cell.lane,
            },
        ]
    } else {
        vec![cell]
    }
}

/// Leadership a fighter takes up.
/// The place a fighter (large or not) takes at `cell`, if `taken` says it is free (for
/// a large creature, both of its lane's places).
fn free_place(cell: Cell, large: bool, taken: impl Fn(Cell) -> bool) -> Result<Cell, SquadError> {
    if !cell.valid() {
        return Err(SquadError::BadCell(format!("lane {}", cell.lane)));
    }
    let cell = placed(cell, large);
    match lane_places(cell, large)
        .into_iter()
        .find(|&cell| taken(cell))
    {
        Some(occupied) => Err(SquadError::Taken(occupied.name())),
        None => Ok(cell),
    }
}

fn cost(large: bool) -> u32 {
    if large { 2 } else { 1 }
}

/// Where a fighter is kept: a large creature's line is always the front.
fn placed(cell: Cell, large: bool) -> Cell {
    if large {
        Cell {
            line: Line::Front,
            lane: cell.lane,
        }
    } else {
        cell
    }
}

/// Whether a fighter kept at `at` stands in `cell`.
fn covers(at: Cell, large: bool, cell: Cell) -> bool {
    at.lane == cell.lane && (large || at.line == cell.line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::figure::{AEGIS_KNIGHT, DRAGON, GILDED_AEGIS, PALADIN, SPY};

    fn cell(name: &str) -> Cell {
        Cell::parse(name).expect(name)
    }

    #[test]
    fn places_are_named_and_read_back() {
        for cell in Cell::all() {
            assert_eq!(Cell::parse(&cell.name()), Some(cell));
            assert_eq!(Cell::all()[cell.index()], cell);
        }
        assert_eq!(Cell::parse("  Back   Bottom "), Some(cell("back bottom")));
        for odd in [
            "",
            "front",
            "middle front",
            "front left",
            "front middle back",
        ] {
            assert_eq!(Cell::parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_leader_leads_as_many_as_its_leadership() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        assert_eq!((squad.used(), squad.leadership()), (1, START_LEADERSHIP));
        squad.add(&AEGIS_KNIGHT, 100, cell("front top")).unwrap();
        assert_eq!(
            squad.add(&GILDED_AEGIS, 100, cell("front top")),
            Err(SquadError::Taken("front top".into()))
        );
        // A large creature needs a free lane and counts two.
        assert_eq!(
            squad.add(&DRAGON, 300, cell("back bottom")),
            Err(SquadError::Leadership {
                needed: 4,
                leadership: 3
            })
        );
        squad.add(&GILDED_AEGIS, 500, cell("back bottom")).unwrap();
        assert_eq!(
            squad.units()[1].health,
            GILDED_AEGIS.health,
            "at most whole"
        );
        assert_eq!(squad.used(), 3);
        assert_eq!(
            squad.add(&GILDED_AEGIS, 100, cell("back top")),
            Err(SquadError::Leadership {
                needed: 4,
                leadership: 3
            })
        );
        assert_eq!(squad.at(Cell::FRONT_MIDDLE), Some(Member::Leader));
        assert_eq!(squad.at(cell("back bottom")), Some(Member::Unit(1)));
        assert_eq!(squad.at(cell("back middle")), None);
        assert!(squad.add_named("griffin", "front bottom", None).is_err());
        assert!(squad.add_named("knight", "front left", None).is_err());
    }

    #[test]
    fn a_large_creature_fills_its_lane() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        assert_eq!(
            squad.add(&DRAGON, 300, cell("back middle")),
            Err(SquadError::Taken("front middle".into()))
        );
        squad.add(&DRAGON, 300, cell("back top")).unwrap();
        assert_eq!(squad.units()[0].cell(), cell("front top"));
        assert_eq!(squad.at(cell("front top")), Some(Member::Unit(0)));
        assert_eq!(squad.at(cell("back top")), Some(Member::Unit(0)));
        assert_eq!(squad.used(), 3);
        // A large leader too.
        let dragon = Squad::new(&DRAGON, cell("back bottom"));
        assert_eq!(dragon.leader_cell(), cell("front bottom"));
        assert_eq!(dragon.at(cell("back bottom")), Some(Member::Leader));
        assert_eq!(dragon.used(), 2);
    }

    #[test]
    fn the_fallen_leave_the_squad_after_a_battle() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad
            .add(&AEGIS_KNIGHT, 100, Cell::parse("front top").unwrap())
            .unwrap();
        squad
            .add(&GILDED_AEGIS, 100, Cell::parse("front bottom").unwrap())
            .unwrap();
        let growths = squad.after_battle(&[(0, 500), (999, 0)], Branches::Open);
        assert_eq!(
            growths,
            [Growth::Same, Growth::Same],
            "the fallen gain nothing"
        );
        assert_eq!(squad.units().len(), 1);
        assert!(std::ptr::eq(squad.units()[0].kind, *GILDED_AEGIS));
        assert_eq!(squad.units()[0].health, GILDED_AEGIS.health);
        assert_eq!(squad.used(), 2);
    }

    #[test]
    fn units_grow_with_experience_and_come_back_whole() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad.add(&AEGIS_KNIGHT, 100, cell("front top")).unwrap();
        squad.add(&GILDED_AEGIS, 100, cell("front bottom")).unwrap();
        let knight_bar = experience::needed(&AEGIS_KNIGHT, 1);
        let gilded_bar = experience::needed(&GILDED_AEGIS, 1);
        let growths = squad.after_battle(&[(10, knight_bar), (20, gilded_bar + 3)], Branches::Open);
        assert_eq!(growths, [Growth::Became(&GILDED_AEGIS), Growth::Level(2)]);
        let [became, leveled] = squad.units() else {
            panic!("both stand");
        };
        assert!(std::ptr::eq(became.kind, *GILDED_AEGIS));
        assert_eq!(
            (became.rank, became.health),
            (Rank::FIRST, GILDED_AEGIS.health)
        );
        assert_eq!(leveled.rank, Rank::new(2, 3));
        assert_eq!(leveled.health, experience::at_level(GILDED_AEGIS.health, 2));
        assert!(leveled.health > GILDED_AEGIS.health);
        // Not enough to grow: the wounds stay.
        let growths = squad.after_battle(&[(5, 1), (6, 1)], Branches::Open);
        assert_eq!(growths, [Growth::Same, Growth::Same]);
        assert_eq!(squad.units()[1].health, 6);
    }

    #[test]
    fn resting_heals_each_unit_a_share_of_its_whole_health() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        let whole = experience::at_level(AEGIS_KNIGHT.health, 1);
        squad.add(&AEGIS_KNIGHT, 10, cell("front top")).unwrap();
        squad
            .add(&AEGIS_KNIGHT, whole, cell("front bottom"))
            .unwrap();
        squad.rest(10);
        assert_eq!(squad.units()[0].health, 10 + whole / 10);
        assert_eq!(squad.units()[1].health, whole, "never above whole");
    }

    #[test]
    fn a_spell_wounds_each_unit_down_to_one_and_heals_it_up_to_whole() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        let whole = experience::at_level(AEGIS_KNIGHT.health, 1);
        squad.add(&AEGIS_KNIGHT, 10, cell("front top")).unwrap();
        squad
            .add(&AEGIS_KNIGHT, whole, cell("front bottom"))
            .unwrap();
        // 9 from the first (it keeps 1), 25 from the second.
        assert_eq!(squad.wound(25), 9 + 25);
        assert_eq!(squad.units()[0].health, 1, "a spell never kills");
        assert_eq!(squad.units()[1].health, whole - 25);
        assert_eq!(squad.heal_all(20), 20 + 20);
        assert_eq!(squad.heal_all(whole), whole - 21 + 5);
        assert!(squad.units().iter().all(|unit| unit.health == whole));
        assert_eq!(squad.heal_all(40), 0, "nobody wounded");
    }

    #[test]
    fn leadership_grows_with_the_leaders_levels() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad.set_leader_level(2);
        assert_eq!(squad.leadership(), START_LEADERSHIP + 1);
        squad.set_leader_level(40);
        assert_eq!(squad.leadership(), MOST_LEADERSHIP);
        // Items add to the level's, up to the most; the level keeps them.
        squad.set_leader_level(1);
        squad.set_extra_leadership(1);
        assert_eq!(squad.leadership(), START_LEADERSHIP + 1);
        squad.set_leader_level(2);
        assert_eq!(squad.leadership(), START_LEADERSHIP + 2);
        assert_eq!(squad.leadership_with(0), START_LEADERSHIP + 1);
        squad.set_extra_leadership(0);
        squad.set_leader_level(40);
        assert_eq!(squad.leadership(), MOST_LEADERSHIP);
        // A save's rank and wounds; health at most whole at that level.
        squad
            .add_named("aegis_knight", "back top", Some((999, Rank::new(3, 7))))
            .unwrap();
        let unit = &squad.units()[0];
        assert_eq!(unit.rank, Rank::new(3, 7));
        assert_eq!(unit.health, experience::at_level(AEGIS_KNIGHT.health, 3));
    }

    #[test]
    fn a_spy_leads_nobody_whatever_its_level_and_items() {
        let mut squad = Squad::new(&SPY, Cell::FRONT_MIDDLE);
        assert_eq!(squad.leadership(), 1);
        squad.set_leader_level(5);
        squad.set_extra_leadership(2);
        assert_eq!(squad.leadership(), 1);
        assert!(matches!(
            squad.room_for(&AEGIS_KNIGHT, cell("front top")),
            Err(SquadError::Leadership { .. })
        ));
        assert!(
            squad
                .add(&AEGIS_KNIGHT, AEGIS_KNIGHT.health, cell("front top"))
                .is_err()
        );
        assert!(squad.units().is_empty());
    }

    #[test]
    fn poison_takes_a_share_of_whole_health_but_never_kills() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        let health = AEGIS_KNIGHT.health;
        squad.add(&AEGIS_KNIGHT, health, cell("front top")).unwrap();
        squad
            .add(&AEGIS_KNIGHT, health, cell("front bottom"))
            .unwrap();
        let whole = squad.units()[0].max_health();
        squad.units[1].health = 2;
        // A quarter of whole health from the whole one, the last but 1 from the other.
        assert_eq!(squad.sap(25), whole / 4 + 1);
        assert_eq!(squad.units()[0].health, whole - whole / 4);
        assert_eq!(squad.units()[1].health, 1);
        // Nothing more to take from 1 health.
        squad.units[0].health = 1;
        assert_eq!(squad.sap(25), 0);
        assert_eq!(sapped(100, 100, 0), 1);
        assert_eq!(sapped(1, 100, 50), 0);
        let mut garrison = Garrison::default();
        garrison
            .add_ranked(&AEGIS_KNIGHT, Rank::FIRST, health, cell("back top"))
            .unwrap();
        assert_eq!(garrison.sap(50), whole / 2);
    }

    #[test]
    fn fighters_trade_places_and_large_ones_trade_lanes() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad.add(&AEGIS_KNIGHT, 100, cell("back middle")).unwrap();
        // Into a free place, then onto someone: they trade.
        assert!(squad.swap(Cell::FRONT_MIDDLE, cell("front bottom")));
        assert_eq!(squad.leader_cell(), cell("front bottom"));
        assert!(squad.swap(cell("back middle"), cell("front bottom")));
        assert_eq!(squad.leader_cell(), cell("back middle"));
        assert_eq!(squad.units()[0].cell(), cell("front bottom"));
        // Nothing to move, or nowhere to go.
        assert!(!squad.swap(cell("front top"), cell("back top")));
        assert!(!squad.swap(cell("back middle"), cell("back middle")));

        let mut squad = Squad::new(&PALADIN, cell("front top"));
        squad.add(&DRAGON, 300, cell("front bottom")).unwrap();
        // A small one onto the large one's lane: the lanes trade whole.
        assert!(squad.swap(cell("front top"), cell("back bottom")));
        assert_eq!(squad.leader_cell(), cell("front bottom"));
        assert_eq!(squad.units()[0].cell(), cell("front top"));
        // The large one to an empty lane, and within its own lane: nothing there.
        assert!(squad.swap(cell("back top"), cell("back middle")));
        assert_eq!(squad.units()[0].cell(), cell("front middle"));
        assert!(!squad.swap(cell("front middle"), cell("back middle")));
        assert_eq!(squad.at(cell("back middle")), Some(Member::Unit(0)));
        assert_eq!(squad.at(cell("front bottom")), Some(Member::Leader));
    }

    const SQUAD: Grid = Grid::Squad;
    const GARRISON: Grid = Grid::Garrison;

    /// A paladin at level 2 (leadership 4) leading a knight at "front top", and a
    /// garrison with a knight at "back top".
    fn capital() -> (Squad, Garrison) {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad.set_leader_level(2);
        squad.add(&AEGIS_KNIGHT, 100, cell("front top")).unwrap();
        let mut garrison = Garrison::default();
        garrison
            .add_ranked(&GILDED_AEGIS, Rank::new(2, 5), 90, cell("back top"))
            .unwrap();
        (squad, garrison)
    }

    #[test]
    fn units_move_and_trade_between_a_squad_and_a_garrison() {
        let (mut squad, mut garrison) = capital();
        // Into a free place of the garrison, keeping its health and rank.
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (SQUAD, cell("front top")),
            (GARRISON, cell("front bottom")),
        );
        assert_eq!(moved, Ok(true));
        assert!(squad.units().is_empty());
        assert_eq!(garrison.units().len(), 2);
        assert_eq!(garrison.at(cell("front bottom")), Some(1));
        // The garrison's gilded one into the squad, onto nobody.
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("back top")),
            (SQUAD, cell("back bottom")),
        );
        assert_eq!(moved, Ok(true));
        let unit = &squad.units()[0];
        assert!(std::ptr::eq(unit.kind, *GILDED_AEGIS));
        assert_eq!(
            (unit.health, unit.rank, unit.cell()),
            (90, Rank::new(2, 5), cell("back bottom"))
        );
        // One onto the other: they trade places.
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("front bottom")),
            (SQUAD, cell("back bottom")),
        );
        assert_eq!(moved, Ok(true));
        assert!(std::ptr::eq(squad.units()[0].kind, *AEGIS_KNIGHT));
        assert_eq!(squad.units()[0].cell(), cell("back bottom"));
        assert!(std::ptr::eq(garrison.units()[0].kind, *GILDED_AEGIS));
        assert_eq!(garrison.units()[0].cell(), cell("front bottom"));
        // Nobody in the place picked: nothing moves.
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("back middle")),
            (SQUAD, cell("back top")),
        );
        assert_eq!(moved, Ok(false));
        // Within one grid it is the grid's own swap.
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("front bottom")),
            (GARRISON, cell("back middle")),
        );
        assert_eq!(moved, Ok(true));
        assert_eq!(garrison.at(cell("back middle")), Some(0));
    }

    #[test]
    fn the_leader_stays_and_leadership_holds() {
        let (mut squad, mut garrison) = capital();
        let leader_out = transfer(
            &mut squad,
            &mut garrison,
            (SQUAD, Cell::FRONT_MIDDLE),
            (GARRISON, cell("front middle")),
        );
        assert_eq!(leader_out, Err(SquadError::LeaderStays));
        let onto_leader = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("back top")),
            (SQUAD, Cell::FRONT_MIDDLE),
        );
        assert_eq!(onto_leader, Err(SquadError::LeaderStays));
        // Leadership 4: the paladin and the knight take 2, two more fit, not three.
        for place in ["back middle", "back bottom"] {
            garrison
                .add_ranked(&AEGIS_KNIGHT, Rank::FIRST, 100, cell(place))
                .unwrap();
        }
        for (from, to) in [("back top", "back top"), ("back middle", "back middle")] {
            let moved = transfer(
                &mut squad,
                &mut garrison,
                (GARRISON, cell(from)),
                (SQUAD, cell(to)),
            );
            assert_eq!(moved, Ok(true), "{from}");
        }
        let full = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("back bottom")),
            (SQUAD, cell("back bottom")),
        );
        assert_eq!(
            full,
            Err(SquadError::Leadership {
                needed: 5,
                leadership: 4
            })
        );
        assert_eq!((squad.used(), garrison.units().len()), (4, 1));
        // A trade keeps the count: allowed with the squad full.
        let traded = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("back bottom")),
            (SQUAD, cell("back top")),
        );
        assert_eq!(traded, Ok(true));
    }

    #[test]
    fn a_garrison_takes_no_more_than_its_places() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad.set_leader_level(3);
        for place in ["front top", "front bottom"] {
            squad.add(&AEGIS_KNIGHT, 100, cell(place)).unwrap();
        }
        let mut garrison = Garrison::with_places(2);
        garrison
            .add_ranked(&AEGIS_KNIGHT, Rank::FIRST, 100, cell("back top"))
            .unwrap();
        // A large creature would take 2 more of the 2.
        let full = garrison.add_ranked(&DRAGON, Rank::FIRST, 300, cell("back bottom"));
        assert_eq!(
            full,
            Err(SquadError::Places {
                needed: 3,
                places: 2
            })
        );
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (SQUAD, cell("front top")),
            (GARRISON, cell("back middle")),
        );
        assert_eq!(moved, Ok(true));
        let full = transfer(
            &mut squad,
            &mut garrison,
            (SQUAD, cell("front bottom")),
            (GARRISON, cell("back bottom")),
        );
        assert_eq!(
            full,
            Err(SquadError::Places {
                needed: 3,
                places: 2
            })
        );
        // A trade keeps the count; a city that grows opens more.
        let traded = transfer(
            &mut squad,
            &mut garrison,
            (SQUAD, cell("front bottom")),
            (GARRISON, cell("back top")),
        );
        assert_eq!(traded, Ok(true));
        garrison.set_places(3);
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (SQUAD, cell("front bottom")),
            (GARRISON, cell("back bottom")),
        );
        assert_eq!(moved, Ok(true));
        assert_eq!((garrison.used(), garrison.places()), (3, 3));
        // Healing and a battle's results work as in a squad.
        let first = garrison.units()[0].max_health();
        garrison.after_battle(&[(10, 0), (0, 0), (50, 0)], Branches::Open);
        assert_eq!(garrison.units().len(), 2, "the fallen leave");
        assert_eq!(garrison.units()[0].health, 10);
        garrison.rest(50);
        assert_eq!(garrison.units()[0].health, 10 + first / 2);
    }

    #[test]
    fn a_large_creature_trades_whole_lanes() {
        let mut squad = Squad::new(&PALADIN, cell("front bottom"));
        squad.set_leader_level(4);
        squad.add(&AEGIS_KNIGHT, 100, cell("front top")).unwrap();
        squad.add(&AEGIS_KNIGHT, 100, cell("back top")).unwrap();
        let mut garrison = Garrison::default();
        garrison
            .add_ranked(&DRAGON, Rank::FIRST, 300, cell("back middle"))
            .unwrap();
        assert_eq!(
            garrison.at(cell("front middle")),
            Some(0),
            "it fills its lane"
        );
        // The dragon onto one knight: both knights go to the garrison's middle lane.
        let moved = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("front middle")),
            (SQUAD, cell("back top")),
        );
        assert_eq!(moved, Ok(true));
        assert_eq!(squad.at(cell("back top")), squad.at(cell("front top")));
        assert!(squad.is_large(squad.at(cell("back top")).unwrap()));
        assert_eq!(garrison.units().len(), 2);
        let cells: Vec<Cell> = garrison.units().iter().map(Unit::cell).collect();
        assert!(cells.contains(&cell("front middle")) && cells.contains(&cell("back middle")));
        // Not onto the leader's lane.
        let onto_leader = transfer(
            &mut squad,
            &mut garrison,
            (SQUAD, cell("front top")),
            (GARRISON, cell("back bottom")),
        );
        assert_eq!(
            onto_leader,
            Ok(true),
            "the dragon goes, the leader's lane is not touched"
        );
        let back = transfer(
            &mut squad,
            &mut garrison,
            (GARRISON, cell("back bottom")),
            (SQUAD, cell("back bottom")),
        );
        assert_eq!(back, Err(SquadError::LeaderStays));
    }
}
