//! Hiring in the capital (docs/design.md "Hiring"): a fighter into an empty place of the
//! capital's garrison or of the squad of the hero standing there, and a hero onto the
//! capital's tile while nobody stands on it, each for its gold. The capital hires the
//! first kind of each of its faction's branches and its heroes; the later kinds of a
//! branch come only with experience (see [`super::experience`]).

use super::economy::Treasury;
use super::experience::Rank;
use super::figure::FigureKind;
use super::squad::{Cell, Garrison, Squad, SquadError};

/// A kind the capital hires, for its price in gold.
#[derive(Debug)]
pub struct Offer {
    pub kind: &'static FigureKind,
    pub price: u32,
}

/// The fighters the capital hires, the first kind of each of its faction's branches, and
/// the heroes it hires. *None yet:* they come with the new units (see
/// [`super::figure::kind_named`]); the tests hire the first ones.
#[cfg(not(test))]
pub static FIGHTERS: [Offer; 0] = [];
#[cfg(not(test))]
pub static HEROES: [Offer; 0] = [];
#[cfg(test)]
pub use super::sample_kinds::{FIGHTERS, HEROES};

/// Whether an offer can be hired now, as the hiring window tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Ready,
    TooDear,
    /// Its place cannot take it: why, in English (see [`no_room`]).
    NoRoom(&'static str),
}

/// Why a place refuses a fighter, as the squad screen and the hiring window say it.
pub const TAKEN: &str = "The place is taken";
pub const NO_LEADERSHIP: &str = "The squad has no leadership left for it";
pub const NO_PLACE: &str = "The garrison has no place left for it";
/// Why the capital hires no hero now.
pub const OCCUPIED: &str = "Someone stands in the capital";

/// What a refusal of a squad or a garrison means to the player.
pub fn no_room(error: &SquadError) -> &'static str {
    match error {
        SquadError::Leadership { .. } => NO_LEADERSHIP,
        SquadError::Places { .. } => NO_PLACE,
        SquadError::BadCell(_) | SquadError::Taken(_) | SquadError::LeaderStays => TAKEN,
    }
}

/// The ranks a hired fighter joins: the capital's garrison, or the squad of the hero
/// standing there.
pub enum Ranks<'a> {
    Garrison(&'a mut Garrison),
    Squad(&'a mut Squad),
}

impl Ranks<'_> {
    fn room_for(&self, kind: &FigureKind, cell: Cell) -> Result<Cell, SquadError> {
        match self {
            Ranks::Garrison(garrison) => garrison.room_for(kind, cell),
            Ranks::Squad(squad) => squad.room_for(kind, cell),
        }
    }

    /// Where `offer` stands for `cell` of these ranks with `gold` in the treasury.
    pub fn standing(&self, offer: &Offer, cell: Cell, gold: u32) -> Standing {
        standing(offer, self.room_for(offer.kind, cell), gold)
    }

    /// Hires `offer`'s fighter into `cell`, whole at the first level, and the treasury
    /// pays for it; neither happens unless it stands [`Standing::Ready`].
    pub fn hire(
        &mut self,
        offer: &Offer,
        cell: Cell,
        treasury: &mut Treasury,
    ) -> Result<(), Standing> {
        match self.standing(offer, cell, treasury.gold) {
            Standing::Ready => {}
            refused => return Err(refused),
        }
        let added = match self {
            Ranks::Garrison(garrison) => {
                garrison.add_ranked(offer.kind, Rank::FIRST, u32::MAX, cell)
            }
            Ranks::Squad(squad) => squad.add_ranked(offer.kind, Rank::FIRST, u32::MAX, cell),
        };
        added.map_err(|error| Standing::NoRoom(no_room(&error)))?;
        treasury.gold -= offer.price;
        Ok(())
    }
}

/// Where fighter `offer` stands with `gold` in the treasury, `room` telling whether its
/// place takes it (see [`Squad::room_for`] and [`Garrison::room_for`]).
pub fn standing(offer: &Offer, room: Result<Cell, SquadError>, gold: u32) -> Standing {
    match room {
        Err(error) => Standing::NoRoom(no_room(&error)),
        Ok(_) if gold < offer.price => Standing::TooDear,
        Ok(_) => Standing::Ready,
    }
}

/// Where hero `offer` stands with `gold` in the treasury: a new hero comes onto the
/// capital's tile, so nobody may stand there (`occupied`).
pub fn hero_standing(offer: &Offer, gold: u32, occupied: bool) -> Standing {
    if occupied {
        Standing::NoRoom(OCCUPIED)
    } else if gold < offer.price {
        Standing::TooDear
    } else {
        Standing::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::figure::{self, GILDED_AEGIS, PALADIN};
    use crate::game::world::squad::{Line, START_LEADERSHIP};

    const FRONT_TOP: Cell = Cell {
        line: Line::Front,
        lane: 0,
    };

    #[test]
    fn a_fighter_comes_whole_at_the_first_level_for_its_gold() {
        let offer = &FIGHTERS[0];
        let mut treasury = Treasury::of_gold(100);
        let mut garrison = Garrison::default();
        Ranks::Garrison(&mut garrison)
            .hire(offer, FRONT_TOP, &mut treasury)
            .unwrap();
        assert_eq!(treasury.gold, 100 - offer.price);
        let unit = &garrison.units()[0];
        assert!(std::ptr::eq(unit.kind, offer.kind));
        assert_eq!(unit.cell(), FRONT_TOP);
        assert_eq!(unit.rank, Rank::FIRST);
        assert_eq!(unit.health, offer.kind.health);
    }

    #[test]
    fn nothing_is_paid_for_a_fighter_that_cannot_come() {
        let offer = &FIGHTERS[0];
        let mut garrison = Garrison::default();
        let mut poor = Treasury::of_gold(offer.price - 1);
        assert_eq!(
            Ranks::Garrison(&mut garrison).hire(offer, FRONT_TOP, &mut poor),
            Err(Standing::TooDear)
        );
        assert!(garrison.units().is_empty());

        let mut treasury = Treasury::of_gold(10 * offer.price);
        Ranks::Garrison(&mut garrison)
            .hire(offer, FRONT_TOP, &mut treasury)
            .unwrap();
        let left = treasury.gold;
        assert_eq!(
            Ranks::Garrison(&mut garrison).hire(offer, FRONT_TOP, &mut treasury),
            Err(Standing::NoRoom(TAKEN))
        );
        assert_eq!(treasury.gold, left);
    }

    #[test]
    fn a_squad_takes_no_more_than_its_leadership() {
        let offer = &FIGHTERS[0];
        let mut treasury = Treasury::of_gold(100 * offer.price);
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        let free: Vec<Cell> = Cell::all()
            .into_iter()
            .filter(|&cell| cell != Cell::FRONT_MIDDLE)
            .collect();
        // The leader takes one place of the leadership.
        let room = START_LEADERSHIP as usize - 1;
        for &cell in &free[..room] {
            Ranks::Squad(&mut squad)
                .hire(offer, cell, &mut treasury)
                .unwrap();
        }
        let ranks = Ranks::Squad(&mut squad);
        assert_eq!(
            ranks.standing(offer, free[room], treasury.gold),
            Standing::NoRoom(NO_LEADERSHIP)
        );
    }

    #[test]
    fn a_hero_needs_the_capital_free_and_its_gold() {
        let offer = &HEROES[0];
        assert_eq!(hero_standing(offer, offer.price, false), Standing::Ready);
        assert_eq!(
            hero_standing(offer, offer.price - 1, false),
            Standing::TooDear
        );
        assert_eq!(
            hero_standing(offer, offer.price, true),
            Standing::NoRoom(OCCUPIED)
        );
    }

    #[test]
    fn the_capital_hires_first_kinds_and_heroes_by_name() {
        for offer in FIGHTERS.iter().chain(&HEROES) {
            assert!(offer.price > 0);
            assert!(
                figure::kind_named(&offer.kind.name.to_lowercase().replace(' ', "_")).is_some()
            );
            assert!(
                crate::game::locale::is_translated(offer.kind.name),
                "{}",
                offer.kind.name
            );
        }
        // A later kind of a branch is grown into, not hired.
        assert!(
            !FIGHTERS
                .iter()
                .any(|offer| std::ptr::eq(offer.kind, &GILDED_AEGIS))
        );
        for text in [TAKEN, NO_LEADERSHIP, NO_PLACE, OCCUPIED] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }
}
