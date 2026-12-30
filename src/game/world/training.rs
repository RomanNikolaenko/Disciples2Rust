//! Training camps on the map (docs/design.md "Training camps"): a hero of the player's
//! standing on a camp's tile pays gold to fill the experience bar of itself or of a
//! fighter it leads, which then grows as after a battle: the next kind of its branch, or
//! a level (a hero only gains levels). There is no limit beyond the gold.
//!
//! The price is a starting value (*default*).

use super::buildings::{self, Building};
use super::experience::{self, Branches, Growth, Rank};
use super::figure::FigureKind;
use super::squad::Squad;

/// *Default:* the gold a point of experience costs.
pub const GOLD_PER_POINT: u32 = 1;

/// A training camp on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainingCamp {
    pub tile: (usize, usize),
}

impl TrainingCamp {
    /// Its name, as the map's sign and the hover line show it.
    pub const NAME: &'static str = "Training Camp";
}

/// Whom of the hero's squad a lesson is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trainee {
    Hero,
    /// The unit at this index of the squad (see [`super::squad::Squad::units`]).
    Unit(usize),
}

/// Whether a lesson can be had now.
#[derive(Debug, Clone, Copy)]
pub enum Standing {
    Ready,
    TooDear,
    /// The fighter's bar is full and its branch waits for this building of the capital:
    /// a lesson would change nothing.
    Closed(&'static Building),
}

// Buildings are told apart by address (they are statics).
impl PartialEq for Standing {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ready, Self::Ready) | (Self::TooDear, Self::TooDear) => true,
            (Self::Closed(a), Self::Closed(b)) => std::ptr::eq(*a, *b),
            _ => false,
        }
    }
}

impl Eq for Standing {}

/// What filling a fighter's bar would do: the points it lacks, their price, and what it
/// grows into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lesson {
    pub points: u32,
    pub price: u32,
    pub growth: Growth,
}

impl Lesson {
    /// The lesson for a fighter of `kind` at `rank`, growing along `branches`
    /// ([`Branches::Hero`] for a hero).
    pub fn of(kind: &'static FigureKind, rank: Rank, branches: Branches) -> Self {
        let points = experience::needed(kind, rank.level).saturating_sub(rank.experience);
        let mut after = rank;
        let (_, growth) = experience::gain(kind, &mut after, points, branches);
        Self {
            points,
            price: points.saturating_mul(GOLD_PER_POINT),
            growth,
        }
    }

    /// Where it stands for a fighter of `kind` with `gold` in the treasury.
    pub fn standing(&self, kind: &FigureKind, gold: u32) -> Standing {
        if let Growth::Waits(_) = self.growth
            && let Some(building) = buildings::opening(kind)
        {
            return Standing::Closed(building);
        }
        if gold < self.price {
            Standing::TooDear
        } else {
            Standing::Ready
        }
    }
}

/// A fighter of the hero's squad as the training camp offers it a lesson.
#[derive(Debug, Clone, Copy)]
pub struct Pupil {
    pub trainee: Trainee,
    pub kind: &'static FigureKind,
    pub rank: Rank,
    pub lesson: Lesson,
    pub standing: Standing,
}

/// The hero (its `kind` and `rank`) and then each unit of its `squad`, with the lesson
/// each would have, the units growing along `branches`, and where each stands with
/// `gold` in the treasury.
pub fn pupils(
    kind: &'static FigureKind,
    rank: Rank,
    squad: &Squad,
    branches: Branches,
    gold: u32,
) -> Vec<Pupil> {
    let pupil = |trainee, kind: &'static FigureKind, rank, branches| {
        let lesson = Lesson::of(kind, rank, branches);
        Pupil {
            trainee,
            kind,
            rank,
            lesson,
            standing: lesson.standing(kind, gold),
        }
    };
    std::iter::once(pupil(Trainee::Hero, kind, rank, Branches::Hero))
        .chain(
            squad
                .units()
                .iter()
                .enumerate()
                .map(|(index, unit)| pupil(Trainee::Unit(index), unit.kind, unit.rank, branches)),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::buildings::Buildings;
    use crate::game::world::economy::Treasury;
    use crate::game::world::figure::{AEGIS_KNIGHT, GILDED_AEGIS, PALADIN};
    use crate::game::world::samples::GILDED_HALL;
    use crate::game::world::squad::{Cell, Squad};

    #[test]
    fn a_lesson_costs_the_experience_a_fighter_lacks() {
        let lesson = Lesson::of(&GILDED_AEGIS, Rank::new(2, 40), Branches::Open);
        // The bar at the second level holds 240.
        assert_eq!(lesson.points, 200);
        assert_eq!(lesson.price, 200 * GOLD_PER_POINT);
        assert_eq!(lesson.growth, Growth::Level(3));
        assert_eq!(lesson.standing(&GILDED_AEGIS, 199), Standing::TooDear);
        assert_eq!(lesson.standing(&GILDED_AEGIS, 200), Standing::Ready);

        let hero = Lesson::of(&PALADIN, Rank::FIRST, Branches::Hero);
        assert_eq!((hero.points, hero.growth), (150, Growth::Level(2)));
    }

    #[test]
    fn a_closed_branch_takes_no_lesson_until_its_building_stands() {
        let mut buildings = Buildings::default();
        let rank = Rank::new(1, 30);
        let closed = Lesson::of(&AEGIS_KNIGHT, rank, Branches::Built(&buildings));
        assert_eq!(closed.growth, Growth::Waits(&GILDED_AEGIS));
        assert_eq!(
            closed.standing(&AEGIS_KNIGHT, 1000),
            Standing::Closed(&GILDED_HALL)
        );
        buildings
            .build(&GILDED_HALL, &mut Treasury::of_gold(GILDED_HALL.price))
            .unwrap();
        let open = Lesson::of(&AEGIS_KNIGHT, rank, Branches::Built(&buildings));
        assert_eq!(open.growth, Growth::Became(&GILDED_AEGIS));
        assert_eq!(open.price, 70 * GOLD_PER_POINT);
        assert_eq!(open.standing(&AEGIS_KNIGHT, 1000), Standing::Ready);
    }

    #[test]
    fn a_trained_unit_grows_whole_as_after_a_battle() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad
            .add_ranked(&AEGIS_KNIGHT, Rank::new(1, 30), 40, Cell::all()[0])
            .unwrap();
        let unit = &squad.units()[0];
        let lesson = Lesson::of(unit.kind, unit.rank, Branches::Open);
        let growth = squad.gain(0, lesson.points, Branches::Open);
        assert_eq!(growth, Some(Growth::Became(&GILDED_AEGIS)));
        let unit = &squad.units()[0];
        assert!(std::ptr::eq(unit.kind, *GILDED_AEGIS));
        assert_eq!(unit.rank, Rank::FIRST);
        assert_eq!(unit.health, GILDED_AEGIS.health);
        assert_eq!(squad.gain(5, 10, Branches::Open), None);
    }

    #[test]
    fn the_hero_comes_first_then_its_units() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad
            .add_ranked(&GILDED_AEGIS, Rank::new(2, 40), u32::MAX, Cell::all()[0])
            .unwrap();
        let pupils = pupils(&PALADIN, Rank::new(1, 100), &squad, Branches::Open, 100);
        assert_eq!(pupils.len(), 2);
        assert_eq!(pupils[0].trainee, Trainee::Hero);
        assert_eq!(pupils[0].lesson.points, 50);
        assert_eq!(pupils[0].standing, Standing::Ready);
        assert_eq!(pupils[1].trainee, Trainee::Unit(0));
        assert_eq!(pupils[1].standing, Standing::TooDear);
    }
}
