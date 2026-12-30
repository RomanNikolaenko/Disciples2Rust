//! Experience and levels (docs/design.md, "Experience").
//!
//! Each foe that falls in a battle is worth experience to those still fighting it (see
//! [`super::battle::Battle::spoils`]). A fighter's experience fills a bar; a full bar
//! makes it the next kind of its branch (the Aegis Knight becomes the Gilded Aegis),
//! starting again from the first level, or, for a kind at the end of its branch, raises
//! its level. The player's fighters grow into the next kind only once the capital's
//! building that opens the branch stands (see [`super::buildings`]): until then a full
//! bar waits. A hero never changes kind: it only gains levels, and each one widens its
//! leadership (see [`super::squad`]). Each level above the first adds a share of the
//! kind's health, damage and worth, and growing heals the fighter whole.
//!
//! The numbers are starting values to tune (*defaults* in docs/design.md).

use super::buildings::Buildings;
use super::figure::FigureKind;

/// What each level above the first adds to the kind's health, damage and worth
/// (percent).
pub const LEVEL_BONUS: u32 = 10;

/// A fighter's level, from 1, and the experience it has towards its next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    pub level: u32,
    pub experience: u32,
}

impl Rank {
    /// A fighter as it is hired.
    pub const FIRST: Self = Self {
        level: 1,
        experience: 0,
    };

    /// A rank as a save or a map gives it (a level below 1 counts as 1).
    pub fn new(level: u32, experience: u32) -> Self {
        Self {
            level: level.max(1),
            experience,
        }
    }
}

impl Default for Rank {
    fn default() -> Self {
        Self::FIRST
    }
}

/// What experience made of a fighter.
#[derive(Debug, Clone, Copy)]
pub enum Growth {
    /// Nothing yet.
    Same,
    /// It reached this level.
    Level(u32),
    /// It became this kind (the next of its branch).
    Became(&'static FigureKind),
    /// Its bar is full, but the building that opens its branch into this kind does not
    /// stand yet: it waits.
    Waits(&'static FigureKind),
}

impl Growth {
    /// It gained a level or became the next kind (and so is healed whole).
    pub fn grew(self) -> bool {
        matches!(self, Self::Level(_) | Self::Became(_))
    }
}

/// The branches a fighter may grow along (see [`gain`]).
#[derive(Debug, Clone, Copy)]
pub enum Branches<'a> {
    /// None: a hero only gains levels.
    Hero,
    /// Every one: a side with no capital to build in (the neutral guards, the rival's).
    Open,
    /// Those its side's capital opened (see [`Buildings::opens`]).
    Built(&'a Buildings),
}

impl Branches<'_> {
    /// The branches of the player's fighters: those `buildings` opened, or every one
    /// without a capital to build them in.
    pub fn of(buildings: Option<&Buildings>) -> Branches<'_> {
        buildings.map_or(Branches::Open, Branches::Built)
    }
}

// Kinds are told apart by address (they are statics), as the world screen does.
impl PartialEq for Growth {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Same, Self::Same) => true,
            (Self::Level(a), Self::Level(b)) => a == b,
            (Self::Became(a), Self::Became(b)) | (Self::Waits(a), Self::Waits(b)) => {
                std::ptr::eq(*a, *b)
            }
            _ => false,
        }
    }
}

impl Eq for Growth {}

/// `value` (a kind's health, damage or worth) at `level`.
pub fn at_level(value: u32, level: u32) -> u32 {
    let bonus = LEVEL_BONUS.saturating_mul(level.max(1) - 1);
    let grown = u64::from(value) * u64::from(100 + bonus) / 100;
    u32::try_from(grown).unwrap_or(u32::MAX)
}

/// The experience a fighter of `kind` at `level` needs to fill its bar: the kind's at
/// the first level, half as much again with every level after (100, 150, 200...).
pub fn needed(kind: &FigureKind, level: u32) -> u32 {
    (kind.experience.saturating_mul(level.max(1) + 1) / 2).max(1)
}

/// How much of `points` a fighter of `kind` at `rank` takes that got away from a battle:
/// it learns, but short of the next step.
pub fn short_of_growing(kind: &FigureKind, rank: Rank, points: u32) -> u32 {
    let room = needed(kind, rank.level).saturating_sub(rank.experience);
    points.min(room.saturating_sub(1))
}

/// Adds `points` to a fighter of `kind` at `rank`. Each full bar makes it the next kind
/// of its branch, back at the first level, or else (at the end of its branch, or a hero)
/// raises its level; what is left over counts towards the next bar. A branch `branches`
/// keeps closed stops the bar full: the points beyond it are lost, and the next gain,
/// even of none, makes the next kind once the branch is open. Returns its kind afterwards
/// and what happened (a change of kind over a level, a level over waiting).
pub fn gain(
    kind: &'static FigureKind,
    rank: &mut Rank,
    points: u32,
    branches: Branches,
) -> (&'static FigureKind, Growth) {
    let mut kind = kind;
    let mut growth = Growth::Same;
    rank.level = rank.level.max(1);
    rank.experience = rank.experience.saturating_add(points);
    // Ends: every step takes at least one point, and the bar grows with the level.
    loop {
        let bar = needed(kind, rank.level);
        if rank.experience < bar {
            break;
        }
        let next = match branches {
            Branches::Hero => None,
            Branches::Open | Branches::Built(_) => kind.upgrade,
        };
        let open = match branches {
            Branches::Built(buildings) => buildings.opens(kind),
            Branches::Hero | Branches::Open => true,
        };
        match next {
            Some(next) if open => {
                rank.experience -= bar;
                kind = next;
                rank.level = 1;
                growth = Growth::Became(next);
            }
            Some(next) => {
                rank.experience = bar;
                if !growth.grew() {
                    growth = Growth::Waits(next);
                }
                break;
            }
            None => {
                rank.experience -= bar;
                rank.level += 1;
                if !matches!(growth, Growth::Became(_)) {
                    growth = Growth::Level(rank.level);
                }
            }
        }
    }
    (kind, growth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::figure::{AEGIS_KNIGHT, GILDED_AEGIS, PALADIN};

    #[test]
    fn each_level_adds_a_tenth_of_the_kind() {
        assert_eq!(at_level(100, 1), 100);
        assert_eq!(at_level(100, 2), 110);
        assert_eq!(at_level(28, 3), 33);
        assert_eq!(at_level(100, 0), 100);
        assert_eq!(at_level(u32::MAX, 3), u32::MAX);
    }

    #[test]
    fn the_bar_grows_by_half_with_each_level() {
        let first = AEGIS_KNIGHT.experience;
        assert_eq!(needed(&AEGIS_KNIGHT, 1), first);
        assert_eq!(needed(&AEGIS_KNIGHT, 2), first * 3 / 2);
        assert_eq!(needed(&AEGIS_KNIGHT, 3), first * 2);
    }

    #[test]
    fn one_that_got_away_learns_short_of_the_next_step() {
        let bar = needed(&AEGIS_KNIGHT, 1);
        let short =
            |experience, points| short_of_growing(&AEGIS_KNIGHT, Rank::new(1, experience), points);
        assert_eq!(short(0, 10), 10);
        assert_eq!(short(bar - 5, 10), 4);
        assert_eq!(short(bar, 10), 0, "a full bar that waits stays as it is");
    }

    #[test]
    fn a_full_bar_makes_the_next_kind_of_the_branch() {
        let mut rank = Rank::new(1, 10);
        let bar = needed(&AEGIS_KNIGHT, 1);
        let (kind, growth) = gain(&AEGIS_KNIGHT, &mut rank, bar - 11, Branches::Open);
        assert!(std::ptr::eq(kind, *AEGIS_KNIGHT));
        assert_eq!((growth, rank), (Growth::Same, Rank::new(1, bar - 1)));

        let (kind, growth) = gain(&AEGIS_KNIGHT, &mut rank, 6, Branches::Open);
        assert!(std::ptr::eq(kind, *GILDED_AEGIS));
        assert_eq!(growth, Growth::Became(&GILDED_AEGIS));
        assert_eq!(rank, Rank::new(1, 5), "what is left over counts");
    }

    #[test]
    fn the_end_of_a_branch_and_a_hero_gain_levels() {
        assert!(GILDED_AEGIS.upgrade.is_none());
        let mut rank = Rank::FIRST;
        let points = needed(&GILDED_AEGIS, 1) + needed(&GILDED_AEGIS, 2);
        let (kind, growth) = gain(&GILDED_AEGIS, &mut rank, points, Branches::Open);
        assert!(std::ptr::eq(kind, *GILDED_AEGIS));
        assert_eq!((growth, rank), (Growth::Level(3), Rank::new(3, 0)));

        // A hero whose kind had a next one would still only gain levels.
        let mut rank = Rank::FIRST;
        let (kind, growth) = gain(
            &AEGIS_KNIGHT,
            &mut rank,
            needed(&AEGIS_KNIGHT, 1),
            Branches::Hero,
        );
        assert!(std::ptr::eq(kind, *AEGIS_KNIGHT));
        assert_eq!(growth, Growth::Level(2));

        let mut rank = Rank::FIRST;
        assert_eq!(gain(&PALADIN, &mut rank, 0, Branches::Hero).1, Growth::Same);
    }

    #[test]
    fn a_closed_branch_waits_with_a_full_bar_until_its_building_stands() {
        use crate::game::world::economy::Treasury;
        use crate::game::world::samples::GILDED_HALL;
        let mut buildings = Buildings::default();
        let bar = needed(&AEGIS_KNIGHT, 1);
        let mut rank = Rank::new(1, bar - 10);
        let (kind, growth) = gain(&AEGIS_KNIGHT, &mut rank, 40, Branches::Built(&buildings));
        assert!(std::ptr::eq(kind, *AEGIS_KNIGHT));
        assert_eq!(growth, Growth::Waits(&GILDED_AEGIS));
        assert!(!growth.grew());
        assert_eq!(rank, Rank::new(1, bar), "full, the rest lost");
        // Another battle: still waiting, still full.
        let (_, growth) = gain(&AEGIS_KNIGHT, &mut rank, 25, Branches::Built(&buildings));
        assert_eq!(
            (growth, rank),
            (Growth::Waits(&GILDED_AEGIS), Rank::new(1, bar))
        );
        // The building stands: the next battle makes the next kind, even with nothing
        // gained in it.
        buildings
            .build(&GILDED_HALL, &mut Treasury::of_gold(GILDED_HALL.price))
            .unwrap();
        let (kind, growth) = gain(&AEGIS_KNIGHT, &mut rank, 0, Branches::Built(&buildings));
        assert!(std::ptr::eq(kind, *GILDED_AEGIS));
        assert_eq!((growth, rank), (Growth::Became(&GILDED_AEGIS), Rank::FIRST));
        // Short of a full bar a closed branch changes nothing; nor does it at the end
        // of a branch.
        let closed = Buildings::default();
        let mut rank = Rank::FIRST;
        assert_eq!(
            gain(&AEGIS_KNIGHT, &mut rank, 5, Branches::Built(&closed)).1,
            Growth::Same
        );
        let mut rank = Rank::FIRST;
        let (_, growth) = gain(
            &GILDED_AEGIS,
            &mut rank,
            needed(&GILDED_AEGIS, 1),
            Branches::Built(&closed),
        );
        assert_eq!(growth, Growth::Level(2));
        assert!(matches!(Branches::of(None), Branches::Open));
    }

    #[test]
    fn a_change_of_kind_is_told_over_the_levels_after_it() {
        let mut rank = Rank::FIRST;
        let points = needed(&AEGIS_KNIGHT, 1) + needed(&GILDED_AEGIS, 1);
        let (kind, growth) = gain(&AEGIS_KNIGHT, &mut rank, points, Branches::Open);
        assert!(std::ptr::eq(kind, *GILDED_AEGIS));
        assert_eq!(
            (growth, rank),
            (Growth::Became(&GILDED_AEGIS), Rank::new(2, 0))
        );
    }
}
