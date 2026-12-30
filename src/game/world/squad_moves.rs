//! What may be dragged where on the squad screen (see [`super::squad_view`]), and what
//! that does: fighters among their places, a hero's items among its bag, the places it
//! wears them in and its squad.
//!
//! What a drop does is asked of the rules themselves (see [`super::squad`] and
//! [`super::items`]) on a copy, as Gallean's screens do (see `licenses/GALLEAN.md`): so
//! what lights up as a drag begins is just what a drop would do.

use super::figure::Figure;
use super::hire::{NO_LEADERSHIP, NO_PLACE};
use super::items::Change;
use super::squad::{self, Cell, Garrison, Grid, Member, Squad, SquadError};

/// Refused taking the leader out of its squad.
pub const LEADER_STAYS: &str = "The hero stays with the squad";

/// What the pointer drags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// The fighter in this place.
    Fighter(Grid, Cell),
    /// The item worn in this place (of `super::items::PLACES`).
    Worn(usize),
    /// The bag's item with this index.
    Carried(usize),
}

/// Where it may be let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Onto {
    /// A fighter's place, whether anyone stands there or not.
    Place(Grid, Cell),
    /// The hero itself, standing in its window.
    Hero,
    /// A place it wears an item in.
    Worn(usize),
    /// The bag, at this index (past its end: at the end).
    Bag(usize),
}

/// What a drop does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Deed {
    Move((Grid, Cell), (Grid, Cell)),
    Change(Change),
    /// `member` drinks the bag's potion.
    Drink {
        index: usize,
        member: Member,
    },
}

/// What dropping `held` onto `onto` is about, whether the rules allow it or not; `None`
/// if nothing (an item on another's fighter, a fighter in the bag). `squad` is the
/// hero's; `worn_type` tells whether the bag's item at an index is one to wear.
fn deed(
    held: Held,
    onto: Onto,
    squad: Option<&Squad>,
    worn_type: impl Fn(usize) -> bool,
) -> Option<Deed> {
    let deed = match (held, onto) {
        (Held::Fighter(grid, cell), Onto::Place(to_grid, to)) => {
            Deed::Move((grid, cell), (to_grid, to))
        }
        (Held::Carried(index), Onto::Hero) if worn_type(index) => Deed::Change(Change::Wear(index)),
        (Held::Carried(index), Onto::Hero) => Deed::Drink {
            index,
            member: Member::Leader,
        },
        (Held::Carried(index), Onto::Place(Grid::Squad, cell)) => {
            let member = squad?.at(cell)?;
            match member {
                Member::Leader if worn_type(index) => Deed::Change(Change::Wear(index)),
                member => Deed::Drink { index, member },
            }
        }
        (Held::Carried(index), Onto::Worn(place)) => Deed::Change(Change::WearAt { index, place }),
        (Held::Carried(from), Onto::Bag(to)) => Deed::Change(Change::Reorder { from, to }),
        (Held::Worn(place), Onto::Bag(index)) => Deed::Change(Change::TakeOff { place, index }),
        (Held::Worn(from), Onto::Worn(to)) => Deed::Change(Change::Shift { from, to }),
        _ => return None,
    };
    Some(deed)
}

fn deed_of(held: Held, onto: Onto, figure: Option<&Figure>) -> Option<Deed> {
    let worn_type = |index: usize| {
        let item = figure.and_then(|figure| figure.gear.bag().get(index));
        item.is_some_and(|item| item.slot().is_some())
    };
    deed(held, onto, figure.map(|figure| &figure.squad), worn_type)
}

/// Whether dropping `held` onto `onto` would change anything. `figure` is the one whose
/// squad is shown, `garrison` the one beside it.
pub fn would(held: Held, onto: Onto, figure: Option<&Figure>, garrison: Option<&Garrison>) -> bool {
    match deed_of(held, onto, figure) {
        Some(Deed::Move(from, to)) => {
            let mut squad = figure.map(|figure| figure.squad.clone());
            let mut garrison = garrison.cloned();
            move_fighter(squad.as_mut(), garrison.as_mut(), from, to) == Ok(true)
        }
        Some(Deed::Change(change)) => {
            figure.is_some_and(|figure| matches!(figure.regeared(change), Ok(Some(_))))
        }
        Some(Deed::Drink { index, member }) => {
            figure.is_some_and(|figure| figure.healing(index, member).is_ok())
        }
        None => false,
    }
}

/// Drops `held` onto `onto`. Returns whether that changed anything; refused with the
/// reason.
pub fn drop_onto(
    held: Held,
    onto: Onto,
    figure: Option<&mut Figure>,
    garrison: Option<&mut Garrison>,
) -> Result<bool, &'static str> {
    let changed = match (deed_of(held, onto, figure.as_deref()), figure) {
        (Some(Deed::Move(from, to)), figure) => {
            let squad = figure.map(|figure| &mut figure.squad);
            move_fighter(squad, garrison, from, to)?
        }
        (Some(Deed::Change(change)), Some(figure)) => figure.regear(change)?,
        (Some(Deed::Drink { index, member }), Some(figure)) => {
            figure.drink(index, member)?;
            true
        }
        _ => false,
    };
    if changed {
        tracing::info!(?held, ?onto, "dropped");
    }
    Ok(changed)
}

/// Moves the fighter of one place to another (see [`squad::transfer`]) in the squad and
/// the garrison shown, either of which may be alone.
fn move_fighter(
    squad: Option<&mut Squad>,
    garrison: Option<&mut Garrison>,
    from: (Grid, Cell),
    to: (Grid, Cell),
) -> Result<bool, &'static str> {
    let moved = match (squad, garrison) {
        (Some(squad), Some(garrison)) => squad::transfer(squad, garrison, from, to),
        (Some(squad), None) if (from.0, to.0) == (Grid::Squad, Grid::Squad) => {
            Ok(squad.swap(from.1, to.1))
        }
        (None, Some(garrison)) if (from.0, to.0) == (Grid::Garrison, Grid::Garrison) => {
            Ok(garrison.swap(from.1, to.1))
        }
        _ => Ok(false),
    };
    moved.map_err(|error| match error {
        SquadError::LeaderStays => LEADER_STAYS,
        SquadError::Leadership { .. } => NO_LEADERSHIP,
        _ => NO_PLACE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::samples::{KNIGHT, PALADIN};

    fn cell(name: &str) -> Cell {
        Cell::parse(name).unwrap()
    }

    /// A paladin in the front line's middle and a knight in the back line's top place.
    fn squad() -> Squad {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad.add(&KNIGHT, KNIGHT.health, cell("back top")).unwrap();
        squad
    }

    #[test]
    fn fighters_trade_places_and_the_leader_stays_with_its_squad() {
        let (leader, knight, free) = (Cell::FRONT_MIDDLE, cell("back top"), cell("front bottom"));
        let here = |cell| (Grid::Squad, cell);
        let mut alone = squad();
        let mut go = |from, to| move_fighter(Some(&mut alone), None, from, to);
        assert_eq!(go(here(knight), here(free)), Ok(true));
        assert_eq!(go(here(free), here(leader)), Ok(true), "they trade");
        assert_eq!(go(here(free), here(free)), Ok(false), "where it stands");
        assert_eq!(go(here(knight), here(free)), Ok(false), "nobody is there");
        assert_eq!(go(here(leader), (Grid::Garrison, free)), Ok(false));

        let mut squad = squad();
        let mut garrison = Garrison::with_places(1);
        let mut go = |from, to| move_fighter(Some(&mut squad), Some(&mut garrison), from, to);
        let there = (Grid::Garrison, free);
        assert_eq!(go(here(leader), there), Err(LEADER_STAYS));
        assert_eq!(go(here(knight), there), Ok(true));
        assert_eq!(go(there, here(knight)), Ok(true));
        let mut full = Garrison::with_places(0);
        let refused = move_fighter(Some(&mut squad), Some(&mut full), here(knight), there);
        assert_eq!(refused, Err(NO_PLACE));
    }

    #[test]
    fn a_drop_is_about_what_is_held_and_where_it_goes() {
        let squad = squad();
        let about = |held, onto| deed(held, onto, Some(&squad), |index| index < 5);
        let leader = Onto::Place(Grid::Squad, Cell::FRONT_MIDDLE);
        let knight = Onto::Place(Grid::Squad, cell("back top"));
        let wear = |index| Some(Deed::Change(Change::Wear(index)));
        let drink = |index, member| Some(Deed::Drink { index, member });
        // An item to wear goes on the hero, wherever it is; a potion is drunk by whoever
        // it is dropped on.
        assert_eq!(about(Held::Carried(1), Onto::Hero), wear(1));
        assert_eq!(about(Held::Carried(1), leader), wear(1));
        assert_eq!(
            about(Held::Carried(7), Onto::Hero),
            drink(7, Member::Leader)
        );
        assert_eq!(about(Held::Carried(7), leader), drink(7, Member::Leader));
        assert_eq!(about(Held::Carried(7), knight), drink(7, Member::Unit(0)));
        let nobody = Onto::Place(Grid::Squad, cell("front bottom"));
        assert_eq!(about(Held::Carried(7), nobody), None);
        let other = Onto::Place(Grid::Garrison, cell("back top"));
        assert_eq!(about(Held::Carried(7), other), None);
        // What is worn goes into the bag or to another place, not onto fighters.
        assert_eq!(
            about(Held::Worn(2), Onto::Bag(4)),
            Some(Deed::Change(Change::TakeOff { place: 2, index: 4 }))
        );
        assert_eq!(
            about(Held::Worn(2), Onto::Worn(3)),
            Some(Deed::Change(Change::Shift { from: 2, to: 3 }))
        );
        assert_eq!(about(Held::Worn(2), leader), None);
        // A fighter goes among its own.
        let fighter = Held::Fighter(Grid::Squad, cell("back top"));
        assert_eq!(about(fighter, Onto::Bag(0)), None);
        assert_eq!(about(fighter, Onto::Hero), None);
        assert!(about(fighter, leader).is_some());
    }

    #[test]
    fn the_reasons_are_translated() {
        for text in [LEADER_STAYS, NO_LEADERSHIP, NO_PLACE] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }
}
