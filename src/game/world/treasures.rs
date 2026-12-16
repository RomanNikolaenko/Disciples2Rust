//! Treasures and bags of goods lying on the map (docs/design.md "Treasures"): a
//! treasure holds gold and mana, a bag of goods holds items, each as the map gives it.
//! A hero of the player's takes one by stepping on its tile, walking through or
//! stopping; it is gone for good then. A neutral standing on one guards it: it has to be
//! beaten first, as the blade dancer on the western mine.

use super::economy::Treasury;
use super::items::{Gear, Item};

/// What lies on a tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hoard {
    /// A treasure: gold and mana for the side's treasury.
    Riches(Treasury),
    /// A bag of goods: items for the hero's bag.
    Goods(Vec<&'static Item>),
}

impl Hoard {
    /// Holds nothing (a map's mistake: such a hoard is left off the map).
    pub fn is_empty(&self) -> bool {
        match self {
            Hoard::Riches(riches) => *riches == Treasury::default(),
            Hoard::Goods(items) => items.is_empty(),
        }
    }
}

/// A treasure or a bag of goods on its tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treasure {
    pub tile: (usize, usize),
    pub hoard: Hoard,
    /// Someone took it: it is gone from the map.
    pub taken: bool,
}

impl Treasure {
    /// What the map calls it (its sign, the hovered tile's line).
    pub fn name(&self) -> &'static str {
        match self.hoard {
            Hoard::Riches(_) => "Treasure",
            Hoard::Goods(_) => "Bag of goods",
        }
    }

    /// Gives what it holds, once: riches into the side's `treasury`, goods into the
    /// hero's bag (`gear`; worn items too, to put on from the equipment screen). False
    /// when it was taken already.
    pub fn take(&mut self, treasury: &mut Treasury, gear: &mut Gear) -> bool {
        if self.taken {
            return false;
        }
        self.taken = true;
        match &self.hoard {
            Hoard::Riches(riches) => treasury.add(*riches),
            Hoard::Goods(items) => {
                for &item in items {
                    gear.carry(item);
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::economy::Mana;
    use crate::game::world::items;

    fn item(key: &str) -> &'static Item {
        items::named(key).unwrap()
    }

    #[test]
    fn a_treasure_fills_the_treasury_once() {
        let mut riches = Treasury::of_gold(150);
        riches.add(Treasury::of_mana(Mana::Dawn, 15));
        let mut treasure = Treasure {
            tile: (25, 22),
            hoard: Hoard::Riches(riches),
            taken: false,
        };
        assert_eq!(treasure.name(), "Treasure");
        let mut treasury = Treasury::of_gold(40);
        let mut gear = Gear::default();
        assert!(treasure.take(&mut treasury, &mut gear));
        assert_eq!(treasury.gold, 190);
        assert_eq!(treasury.mana(Mana::Dawn), 15);
        assert!(gear.bag().is_empty());
        // Gone for good: nothing more comes of it.
        assert!(treasure.taken);
        assert!(!treasure.take(&mut treasury, &mut gear));
        assert_eq!(treasury.gold, 190);
    }

    #[test]
    fn a_bag_of_goods_goes_into_the_heros_bag_even_what_could_be_worn() {
        let goods = vec![item("warding_stone"), item("healing_draught")];
        let mut bag = Treasure {
            tile: (26, 23),
            hoard: Hoard::Goods(goods.clone()),
            taken: false,
        };
        assert_eq!(bag.name(), "Bag of goods");
        let mut treasury = Treasury::default();
        let mut gear = Gear::default();
        gear.carry(item("scroll_of_fire"));
        assert!(bag.take(&mut treasury, &mut gear));
        assert_eq!(
            gear.bag(),
            &[item("scroll_of_fire"), goods[0], goods[1]],
            "after what it carried, in the bag's order"
        );
        assert!(gear.worn().iter().all(Option::is_none));
        assert_eq!(treasury, Treasury::default());
        assert!(!bag.take(&mut treasury, &mut gear));
        assert_eq!(gear.bag().len(), 3);
    }

    #[test]
    fn a_hoard_of_nothing_is_empty() {
        assert!(Hoard::Riches(Treasury::default()).is_empty());
        assert!(Hoard::Goods(Vec::new()).is_empty());
        assert!(!Hoard::Riches(Treasury::of_mana(Mana::Ash, 5)).is_empty());
        assert!(!Hoard::Goods(vec![item("warding_stone")]).is_empty());
    }
}
