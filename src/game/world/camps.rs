//! Mercenary camps on the map (docs/design.md "Mercenary camps"): a hero of the player's
//! standing on a camp's tile hires its mercenaries into its squad for gold. The map sets
//! each camp's mercenaries, any kind at the level it gives, one of each; a mercenary
//! hired is gone from the camp until a new week begins, when the camp has all of the
//! map's again.
//!
//! The prices, the week and where a mercenary stands in the squad are starting values
//! (*defaults*).

use super::battle::Reach;
use super::economy::Treasury;
use super::experience::{self, Rank};
use super::figure::FigureKind;
use super::hire::{NO_LEADERSHIP, Standing};
use super::squad::{Cell, Line, Squad, SquadError};

/// The most mercenaries a camp offers: one page of its window.
pub const MOST_MERCENARIES: usize = 6;
/// Days in a week: a camp has the map's mercenaries again on days 8, 15, 22...
pub const WEEK: u32 = 7;
/// *Default:* a mercenary at the first level costs this many times the gold its kind
/// is worth as a trophy (see [`FigureKind::gold`]).
const PRICE_TIMES_TROPHY: u32 = 3;
/// *Default:* each level above the first adds this share of that price (percent).
const LEVEL_PRICE: u32 = 25;
/// Prices are rounded down to a multiple of this.
const PRICE_STEP: u32 = 5;

/// Why a squad takes no mercenary: every place of it is taken.
pub const NO_PLACE: &str = "The squad has no free place";

/// A fighter a camp offers: its kind and the level it comes at.
#[derive(Debug, Clone, Copy)]
pub struct Mercenary {
    pub kind: &'static FigureKind,
    pub level: u32,
}

impl PartialEq for Mercenary {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.kind, other.kind) && self.level == other.level
    }
}

impl Eq for Mercenary {}

impl Mercenary {
    /// A mercenary of `kind` at `level` (a level below 1 counts as 1).
    pub fn new(kind: &'static FigureKind, level: u32) -> Self {
        Self {
            kind,
            level: level.max(1),
        }
    }

    /// What it costs in gold: dearer with each level.
    pub fn price(&self) -> u32 {
        let base = u64::from(self.kind.gold) * u64::from(PRICE_TIMES_TROPHY);
        let percent = 100 + u64::from(LEVEL_PRICE) * u64::from(self.level - 1);
        let price = base * percent / 100 / u64::from(PRICE_STEP) * u64::from(PRICE_STEP);
        u32::try_from(price).unwrap_or(u32::MAX)
    }

    /// Its health when whole and the damage of its blows, at its level.
    pub fn stats(&self) -> (u32, [u32; 2]) {
        let [low, high] = self.kind.damage;
        let level = self.level;
        (
            experience::at_level(self.kind.health, level),
            [
                experience::at_level(low, level),
                experience::at_level(high, level),
            ],
        )
    }
}

/// A mercenary camp: its tile, the mercenaries the map gives it and those left this
/// week.
#[derive(Debug, Clone)]
pub struct Camp {
    pub tile: (usize, usize),
    stock: Vec<Mercenary>,
    left: Vec<Mercenary>,
}

impl Camp {
    /// Its name, as the map's sign and the hover line show it.
    pub const NAME: &'static str = "Mercenary Camp";

    /// A camp at `tile` with the map's `stock`, every one there (the first
    /// [`MOST_MERCENARIES`] of a longer list).
    pub fn new(tile: (usize, usize), mut stock: Vec<Mercenary>) -> Self {
        if stock.len() > MOST_MERCENARIES {
            tracing::warn!(
                ?tile,
                mercenaries = stock.len(),
                most = MOST_MERCENARIES,
                "a camp offers too many mercenaries: the rest stay away"
            );
            stock.truncate(MOST_MERCENARIES);
        }
        Self {
            tile,
            left: stock.clone(),
            stock,
        }
    }

    /// The camp as a save left it: `left` are this week's mercenaries not yet hired.
    pub fn with_left(mut self, mut left: Vec<Mercenary>) -> Self {
        left.truncate(MOST_MERCENARIES);
        self.left = left;
        self
    }

    /// The mercenaries still in the camp this week.
    pub fn left(&self) -> &[Mercenary] {
        &self.left
    }

    /// A new week: every mercenary of the map's is there again.
    pub fn restock(&mut self) {
        self.left.clone_from(&self.stock);
    }

    /// Where mercenary `index` stands for `squad` with `gold` in the treasury, if the
    /// camp has it.
    pub fn standing(&self, index: usize, squad: &Squad, gold: u32) -> Option<Standing> {
        let mercenary = self.left.get(index)?;
        Some(match place_for(squad, mercenary.kind) {
            Err(why) => Standing::NoRoom(why),
            Ok(_) if gold < mercenary.price() => Standing::TooDear,
            Ok(_) => Standing::Ready,
        })
    }

    /// Hires mercenary `index` into `squad`, whole at its level, in the first place it
    /// fits (see [`place_for`]); the treasury pays and the camp has it no more this
    /// week. `None` if the camp has no such mercenary; nothing changes unless it stands
    /// [`Standing::Ready`].
    pub fn hire(
        &mut self,
        index: usize,
        squad: &mut Squad,
        treasury: &mut Treasury,
    ) -> Option<Result<Mercenary, Standing>> {
        match self.standing(index, squad, treasury.gold)? {
            Standing::Ready => {}
            refused => return Some(Err(refused)),
        }
        let mercenary = self.left[index];
        let joined = place_for(squad, mercenary.kind).and_then(|cell| {
            squad
                .add_ranked(
                    mercenary.kind,
                    Rank::new(mercenary.level, 0),
                    u32::MAX,
                    cell,
                )
                .map_err(|_| NO_PLACE)
        });
        if let Err(why) = joined {
            return Some(Err(Standing::NoRoom(why)));
        }
        treasury.gold -= mercenary.price();
        self.left.remove(index);
        Some(Ok(mercenary))
    }
}

/// The place a fighter of `kind` takes in `squad`: a free one the leadership allows,
/// the front line first for a fighter of hand-to-hand blows and the back line first for
/// others, each line top to bottom; or why there is none.
pub fn place_for(squad: &Squad, kind: &FigureKind) -> Result<Cell, &'static str> {
    let first = match kind.reach {
        Reach::Melee => Line::Front,
        Reach::Ranged | Reach::Magic => Line::Back,
    };
    let mut cells = Cell::all();
    cells.sort_by_key(|cell| cell.line != first);
    let mut why = NO_PLACE;
    for cell in cells {
        match squad.room_for(kind, cell) {
            Ok(place) => return Ok(place),
            Err(SquadError::Leadership { .. }) => why = NO_LEADERSHIP,
            Err(_) => {}
        }
    }
    Err(why)
}

/// Whether a new week begins with the player's turn on `day` (from 1).
pub fn new_week(day: u32) -> bool {
    day > 1 && (day - 1).is_multiple_of(WEEK)
}

/// The day the next week begins after `day` (from 1): 8 for days 1 to 7.
pub fn next_week(day: u32) -> u32 {
    let day = day.max(1);
    day + WEEK - (day - 1) % WEEK
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::figure::{
        AEGIS_KNIGHT, CRIMSON_HARBINGER, DRAGON, PALADIN, UNDERDARK_BLADE_DANCER,
    };
    use crate::game::world::squad::{Member, START_LEADERSHIP};

    fn camp() -> Camp {
        Camp::new(
            (3, 4),
            vec![
                Mercenary::new(&UNDERDARK_BLADE_DANCER, 2),
                Mercenary::new(&CRIMSON_HARBINGER, 1),
            ],
        )
    }

    #[test]
    fn a_mercenary_is_dearer_with_each_level() {
        // The blade dancer is worth 50 gold as a trophy.
        assert_eq!(Mercenary::new(&UNDERDARK_BLADE_DANCER, 1).price(), 150);
        assert_eq!(Mercenary::new(&UNDERDARK_BLADE_DANCER, 2).price(), 185);
        assert_eq!(Mercenary::new(&UNDERDARK_BLADE_DANCER, 3).price(), 225);
        assert_eq!(
            Mercenary::new(&AEGIS_KNIGHT, 0),
            Mercenary::new(&AEGIS_KNIGHT, 1)
        );
        let (health, damage) = Mercenary::new(&AEGIS_KNIGHT, 2).stats();
        assert_eq!((health, damage), (110, [19, 30]));
    }

    #[test]
    fn a_hired_mercenary_joins_whole_at_its_level_and_leaves_the_camp() {
        let mut camp = camp();
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        let mut treasury = Treasury::of_gold(500);
        let hired = camp.hire(0, &mut squad, &mut treasury).unwrap().unwrap();
        assert_eq!(hired, Mercenary::new(&UNDERDARK_BLADE_DANCER, 2));
        assert_eq!(treasury.gold, 500 - 185);
        assert_eq!(camp.left(), [Mercenary::new(&CRIMSON_HARBINGER, 1)]);
        let unit = &squad.units()[0];
        assert!(std::ptr::eq(unit.kind, *UNDERDARK_BLADE_DANCER));
        assert_eq!(unit.rank.level, 2);
        assert_eq!(unit.health, 110);
        // A blade fighter takes the front line, the leader's middle being taken.
        assert_eq!(unit.cell().line, Line::Front);

        // The caster goes to the back line.
        camp.hire(0, &mut squad, &mut treasury).unwrap().unwrap();
        assert_eq!(squad.units()[1].cell().line, Line::Back);
        assert!(camp.left().is_empty());
        assert!(camp.hire(0, &mut squad, &mut treasury).is_none());

        // A new week brings them all back.
        camp.restock();
        assert_eq!(camp.left().len(), 2);
    }

    #[test]
    fn nothing_is_paid_for_a_mercenary_who_cannot_come() {
        let mut camp = camp();
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        let mut poor = Treasury::of_gold(100);
        assert_eq!(
            camp.hire(0, &mut squad, &mut poor),
            Some(Err(Standing::TooDear))
        );
        assert_eq!(poor.gold, 100);
        assert_eq!(camp.left().len(), 2);

        // The leadership full: the leader and two more.
        let mut treasury = Treasury::of_gold(1000);
        for _ in 1..START_LEADERSHIP {
            camp.hire(0, &mut squad, &mut treasury).unwrap().unwrap();
            camp.restock();
        }
        let gold = treasury.gold;
        assert_eq!(
            camp.standing(0, &squad, gold),
            Some(Standing::NoRoom(NO_LEADERSHIP))
        );
        assert_eq!(
            camp.hire(0, &mut squad, &mut treasury),
            Some(Err(Standing::NoRoom(NO_LEADERSHIP)))
        );
        assert_eq!(treasury.gold, gold);
    }

    #[test]
    fn a_large_creature_needs_a_whole_lane() {
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad.set_extra_leadership(3);
        let cell = place_for(&squad, &DRAGON).unwrap();
        assert_ne!(cell.lane, 1, "the leader's lane is not whole");
        assert!(matches!(squad.at(Cell::FRONT_MIDDLE), Some(Member::Leader)));
    }

    #[test]
    fn a_week_begins_every_seventh_day() {
        assert!(!new_week(1));
        assert!(!new_week(7));
        assert!(new_week(8));
        assert!(!new_week(9));
        assert!(new_week(15));
        assert_eq!(next_week(1), 8);
        assert_eq!(next_week(7), 8);
        assert_eq!(next_week(8), 15);
        assert_eq!(next_week(0), 8);
    }

    #[test]
    fn a_camp_offers_a_page_at_most() {
        let many = vec![Mercenary::new(&AEGIS_KNIGHT, 1); MOST_MERCENARIES + 2];
        let camp = Camp::new((0, 0), many);
        assert_eq!(camp.left().len(), MOST_MERCENARIES);
    }
}
