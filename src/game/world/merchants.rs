//! Merchants on the map (docs/design.md "Merchants"): each sells the wares the map gives
//! it, one of each listed (two healing draughts are two wares), for their price in gold;
//! a ware bought is gone from its stall. It buys any item of a hero's bag for a quarter
//! of the item's price, and sells it on after. A hero of the player's trades by standing
//! on the merchant's tile.
//!
//! The share a merchant pays is a starting value (*default*); the prices are the items'
//! (see [`super::items`]).

use super::economy::Treasury;
use super::items::{Gear, Item};

/// A merchant pays this part of an item's price for it: a quarter.
const SALE_SHARE: u32 = 4;

/// Refused buying a ware the treasury cannot pay for.
pub const TOO_DEAR: &str = "Not enough gold";

/// What a merchant pays for `item`.
pub fn sale_price(item: &Item) -> u32 {
    item.price / SALE_SHARE
}

/// A merchant on its tile and the wares it still has, in the order it shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merchant {
    pub tile: (usize, usize),
    wares: Vec<&'static Item>,
}

impl Merchant {
    /// What the map calls it (its sign, the hovered tile's line).
    pub const NAME: &'static str = "Merchant";

    pub fn new(tile: (usize, usize), wares: Vec<&'static Item>) -> Self {
        Self { tile, wares }
    }

    pub fn wares(&self) -> &[&'static Item] {
        &self.wares
    }

    /// Sells the ware at `index` for its price from `treasury` into the hero's bag
    /// (`gear`; an item to wear too, to put on from the equipment screen); it is gone
    /// from the stall. Refused (with the reason) when the treasury holds less, and
    /// `None` without a ware there; nothing changes then.
    pub fn buy(
        &mut self,
        index: usize,
        treasury: &mut Treasury,
        gear: &mut Gear,
    ) -> Option<Result<&'static Item, &'static str>> {
        let item = *self.wares.get(index)?;
        if treasury.gold < item.price {
            return Some(Err(TOO_DEAR));
        }
        treasury.gold -= item.price;
        self.wares.remove(index);
        gear.carry(item);
        Some(Ok(item))
    }

    /// Buys the item at `index` of the hero's bag (`gear`) for [`sale_price`] into
    /// `treasury`, to sell it on; `None` without an item there. Returns it and the gold
    /// paid.
    pub fn sell(
        &mut self,
        index: usize,
        treasury: &mut Treasury,
        gear: &mut Gear,
    ) -> Option<(&'static Item, u32)> {
        let item = gear.take(index)?;
        let paid = sale_price(item);
        treasury.gold += paid;
        self.wares.push(item);
        Some((item, paid))
    }

    /// The wares' names, as a save keeps them.
    pub fn keys(&self) -> Vec<String> {
        self.wares.iter().map(|item| item.key.to_owned()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::items::{self, ITEMS};

    fn item(key: &str) -> &'static Item {
        items::named(key).unwrap()
    }

    #[test]
    fn a_ware_is_sold_once_for_its_price() {
        let sword = item("tempered_sword");
        let draught = item("healing_draught");
        let mut merchant = Merchant::new((22, 23), vec![sword, draught, draught]);
        let mut treasury = Treasury::of_gold(sword.price + draught.price - 1);
        let mut gear = Gear::default();
        assert_eq!(merchant.buy(0, &mut treasury, &mut gear), Some(Ok(sword)));
        assert_eq!(treasury.gold, draught.price - 1);
        assert_eq!(gear.bag(), &[sword], "into the bag, even an item to wear");
        assert_eq!(merchant.wares(), &[draught, draught], "gone from the stall");
        assert_eq!(
            merchant.buy(0, &mut treasury, &mut gear),
            Some(Err(TOO_DEAR))
        );
        assert_eq!(treasury.gold, draught.price - 1, "nothing paid");
        assert_eq!(merchant.wares().len(), 2);
        assert_eq!(merchant.buy(5, &mut treasury, &mut gear), None);
        // Two of the same are two wares: one bought, the other stays.
        treasury.gold += 1;
        assert_eq!(merchant.buy(1, &mut treasury, &mut gear), Some(Ok(draught)));
        assert_eq!(merchant.wares(), &[draught]);
        assert_eq!(merchant.keys(), vec!["healing_draught".to_owned()]);
    }

    #[test]
    fn a_merchant_buys_for_a_quarter_and_sells_it_on() {
        let stone = item("warding_stone");
        let mut merchant = Merchant::new((22, 23), Vec::new());
        let mut treasury = Treasury::of_gold(10);
        let mut gear = Gear::default();
        gear.carry(item("scroll_of_fire"));
        gear.carry(stone);
        assert_eq!(
            merchant.sell(1, &mut treasury, &mut gear),
            Some((stone, stone.price / 4))
        );
        assert_eq!(treasury.gold, 10 + 50);
        assert_eq!(gear.bag(), &[item("scroll_of_fire")]);
        assert_eq!(
            merchant.wares(),
            &[stone],
            "for sale now, at its full price"
        );
        assert_eq!(merchant.sell(3, &mut treasury, &mut gear), None);
        // Bought back, it costs the whole price: no gold comes of trading in a ring.
        let mut rich = Treasury::of_gold(stone.price);
        assert_eq!(merchant.buy(0, &mut rich, &mut gear), Some(Ok(stone)));
        assert_eq!(rich.gold, 0);
    }

    #[test]
    fn every_item_has_a_price_and_sells_for_something() {
        for item in &ITEMS {
            assert!(item.price > 0, "{}", item.key);
            assert!(sale_price(item) > 0, "{}", item.key);
            assert!(sale_price(item) < item.price, "{}", item.key);
        }
        assert!(crate::game::locale::is_translated(Merchant::NAME));
        assert!(crate::game::locale::is_translated(TOO_DEAR));
    }
}
