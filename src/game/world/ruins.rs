//! Ruins on the map (docs/design.md "Ruins"): a squad nobody leads guards them, as a
//! city's garrison, and the hero of the player's that beats it takes what lies inside,
//! as the map gives it: gold for the treasury, items for its bag. Looted, the ruins
//! stay where they stood, empty, and a hero walks through them. The guard's wounds stay:
//! a guard that drove a hero off is weaker the next time.

use super::economy::Treasury;
use super::items::{Gear, Item};
use super::squad::Garrison;

/// Ruins on their tile.
#[derive(Debug, Clone)]
pub struct Ruin {
    pub tile: (usize, usize),
    /// The squad guarding them, nobody leading it; it never heals.
    pub guard: Garrison,
    /// The gold inside, for the treasury of the side that loots them.
    pub gold: u32,
    /// The items inside, for the bag of the hero that loots them.
    pub items: Vec<&'static Item>,
    /// Someone took what lay inside: they stand empty.
    pub looted: bool,
}

/// What looted ruins gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loot {
    pub gold: u32,
    pub items: Vec<&'static Item>,
}

impl Ruin {
    /// What the map calls ruins still holding their riches.
    pub const NAME: &'static str = "Ruins";
    /// What the map calls them once looted.
    pub const LOOTED: &'static str = "Looted ruins";
    /// The name over the guard's cards in a battle.
    pub const GUARD: &'static str = "Guard";

    /// Ruins on `tile` holding `gold` and `items`, guarded by `guard`.
    pub fn new(
        tile: (usize, usize),
        guard: Garrison,
        gold: u32,
        items: Vec<&'static Item>,
    ) -> Self {
        Self {
            tile,
            guard,
            gold,
            items,
            looted: false,
        }
    }

    /// What the map calls them (their sign, the hovered tile's line).
    pub fn name(&self) -> &'static str {
        if self.looted {
            Self::LOOTED
        } else {
            Self::NAME
        }
    }

    /// Someone of the guard still stands and something lies inside: a hero walks up to
    /// the ruins and fights, never walks through.
    pub fn guarded(&self) -> bool {
        !self.looted && !self.guard.units().is_empty()
    }

    /// Gives what lies inside, once, when nobody of the guard stands: the gold into the
    /// side's `treasury`, the items into the hero's bag (`gear`; worn items too, to put
    /// on from the equipment screen). `None` while the guard stands or once looted.
    pub fn loot(&mut self, treasury: &mut Treasury, gear: &mut Gear) -> Option<Loot> {
        if self.looted || !self.guard.units().is_empty() {
            return None;
        }
        self.looted = true;
        treasury.gold = treasury.gold.saturating_add(self.gold);
        for &item in &self.items {
            gear.carry(item);
        }
        Some(Loot {
            gold: self.gold,
            items: self.items.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::experience::Branches;
    use crate::game::world::items;

    fn item(key: &str) -> &'static Item {
        items::named(key).unwrap()
    }

    fn guard() -> Garrison {
        let mut guard = Garrison::default();
        guard
            .add_named("underdark_blade_dancer", "front top", None)
            .unwrap();
        guard
            .add_named("crimson_harbinger", "back middle", None)
            .unwrap();
        guard
    }

    #[test]
    fn guarded_ruins_give_nothing_until_the_guard_falls() {
        let mut ruin = Ruin::new(
            (31, 22),
            guard(),
            250,
            vec![item("seal_of_command"), item("scroll_of_storm")],
        );
        assert_eq!(ruin.name(), "Ruins");
        assert!(ruin.guarded());
        let mut treasury = Treasury::of_gold(40);
        let mut gear = Gear::default();
        assert_eq!(ruin.loot(&mut treasury, &mut gear), None);
        assert_eq!(treasury.gold, 40);
        assert!(gear.bag().is_empty());

        // A battle the guard lost to the last fighter: nobody of it stands.
        let results = vec![(0, 0); ruin.guard.units().len()];
        ruin.guard.after_battle(&results, Branches::Open);
        assert!(!ruin.guarded());
        let loot = ruin.loot(&mut treasury, &mut gear).unwrap();
        assert_eq!(loot.gold, 250);
        assert_eq!(
            loot.items,
            [item("seal_of_command"), item("scroll_of_storm")]
        );
        assert_eq!(treasury.gold, 290);
        assert_eq!(
            gear.bag(),
            &loot.items[..],
            "worn items too go into the bag"
        );
        assert!(gear.worn().iter().all(Option::is_none));
        // Looted: they stand empty, and give nothing more.
        assert!(ruin.looted);
        assert_eq!(ruin.name(), "Looted ruins");
        assert_eq!(ruin.loot(&mut treasury, &mut gear), None);
        assert_eq!(treasury.gold, 290);
        assert_eq!(gear.bag().len(), 2);
    }

    #[test]
    fn a_guard_that_drove_a_hero_off_keeps_its_wounds_and_its_dead() {
        let mut ruin = Ruin::new((31, 22), guard(), 100, Vec::new());
        let whole: Vec<u32> = ruin.guard.units().iter().map(|unit| unit.health).collect();
        // The blade dancer fell, the harbinger kept 5 health.
        ruin.guard.after_battle(&[(0, 0), (5, 0)], Branches::Open);
        assert_eq!(ruin.guard.units().len(), 1);
        assert_eq!(ruin.guard.units()[0].health, 5);
        assert!(whole[1] > 5);
        // Still guarded: nothing to take.
        assert!(ruin.guarded());
        let mut treasury = Treasury::default();
        assert_eq!(ruin.loot(&mut treasury, &mut Gear::default()), None);
    }

    #[test]
    fn ruins_nobody_guards_are_looted_by_walking_in() {
        let mut ruin = Ruin::new(
            (3, 4),
            Garrison::default(),
            60,
            vec![item("healing_draught")],
        );
        assert!(!ruin.guarded());
        let mut treasury = Treasury::default();
        let mut gear = Gear::default();
        let loot = ruin.loot(&mut treasury, &mut gear).unwrap();
        assert_eq!(loot.gold, 60);
        assert_eq!(treasury.gold, 60);
        assert_eq!(gear.bag(), &[item("healing_draught")]);
        assert!(!ruin.guarded(), "looted ruins are walked through");
    }
}
