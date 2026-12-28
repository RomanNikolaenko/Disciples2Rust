//! Resource markets on the map (docs/design.md "Resource markets"): a hero of the
//! player's standing on a market's tile buys mana for gold or sells mana for gold. The
//! map sets each market's rates for each kind of mana it trades and the stock of it the
//! market has each week; mana bought is gone from the stock, mana sold joins it, and
//! each new week the stock is at least the map's again.
//!
//! The lot a click trades and what happens to mana sold are starting values
//! (*defaults*).

use super::economy::{Mana, Treasury};

/// *Default:* the most mana a click buys or sells.
pub const LOT: u32 = 10;

/// What a market does with one kind of mana, as the map gives it: the gold the player
/// pays for a unit (`buy`, 0 when the market sells none), the gold the player gets for
/// a unit (`sell`, 0 when it buys none) and the mana it has each week (`stock`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    pub kind: Mana,
    pub buy: u32,
    pub sell: u32,
    pub stock: u32,
}

/// What the player does at a market: buys or sells a kind of mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deal {
    Buy(Mana),
    Sell(Mana),
}

impl Deal {
    pub fn kind(self) -> Mana {
        match self {
            Deal::Buy(kind) | Deal::Sell(kind) => kind,
        }
    }
}

/// Whether a deal can be made now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Ready,
    /// The treasury lacks the gold.
    TooDear,
    /// The market has none of that mana left this week.
    SoldOut,
    /// The treasury has none of that mana to sell.
    NoMana,
}

/// A deal a market offers now: the mana a click trades, the gold it costs or brings,
/// and whether it can be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub deal: Deal,
    /// The mana a click trades: a lot, or what is left when less; a whole lot when
    /// nothing is (to show what one would cost).
    pub amount: u32,
    /// The gold for a unit.
    pub rate: u32,
    /// The gold the click costs (a purchase) or brings (a sale).
    pub gold: u32,
    /// The market's stock of the mana (a purchase) or the treasury's (a sale).
    pub have: u32,
    pub standing: Standing,
}

/// A resource market: its tile, the rates the map gives it and the mana it has left.
#[derive(Debug, Clone)]
pub struct Market {
    pub tile: (usize, usize),
    rates: Vec<Rate>,
    /// Per rate, the mana of its kind left in the market.
    left: Vec<u32>,
}

impl Market {
    /// Its name, as the map's sign and the hover line show it.
    pub const NAME: &'static str = "Market";

    /// A market at `tile` trading at the map's `rates`, each kind's whole stock there. A
    /// kind given twice keeps its first rate; a market paying more for a unit than it
    /// asks would make gold out of nothing, so such a rate pays what it asks.
    pub fn new(tile: (usize, usize), rates: impl IntoIterator<Item = Rate>) -> Self {
        let mut kept: Vec<Rate> = Vec::new();
        for mut rate in rates {
            if kept.iter().any(|other| other.kind == rate.kind) {
                tracing::warn!(
                    ?tile,
                    kind = rate.kind.key(),
                    "a market trades a mana twice"
                );
                continue;
            }
            if rate.buy > 0 && rate.sell > rate.buy {
                tracing::warn!(
                    ?tile,
                    kind = rate.kind.key(),
                    buy = rate.buy,
                    sell = rate.sell,
                    "a market pays more for mana than it asks: it pays what it asks"
                );
                rate.sell = rate.buy;
            }
            kept.push(rate);
        }
        Self {
            tile,
            left: kept.iter().map(|rate| rate.stock).collect(),
            rates: kept,
        }
    }

    /// The market as a save left it: `left(kind)` is its stock of `kind`, if the save
    /// names it (a kind it does not name keeps the map's stock).
    pub fn with_left(mut self, left: impl Fn(Mana) -> Option<u32>) -> Self {
        for (rate, have) in self.rates.iter().zip(&mut self.left) {
            if let Some(saved) = left(rate.kind) {
                *have = saved;
            }
        }
        self
    }

    /// Each kind it trades and the mana of it left, in the map's order.
    pub fn left(&self) -> impl Iterator<Item = (Mana, u32)> + '_ {
        self.rates
            .iter()
            .zip(&self.left)
            .map(|(rate, &have)| (rate.kind, have))
    }

    /// A new week: the stock of each kind is at least the map's again (mana sold to the
    /// market beyond that stays).
    pub fn restock(&mut self) {
        for (rate, have) in self.rates.iter().zip(&mut self.left) {
            *have = (*have).max(rate.stock);
        }
    }

    /// The deals it offers to `treasury`: for each kind in the map's order, buying it
    /// (if the market sells it) and selling it (if the market buys it).
    pub fn offers(&self, treasury: &Treasury) -> Vec<Offer> {
        let mut offers = Vec::new();
        for (rate, &left) in self.rates.iter().zip(&self.left) {
            if rate.buy > 0 {
                let amount = if left == 0 { LOT } else { left.min(LOT) };
                let gold = amount.saturating_mul(rate.buy);
                let standing = if left == 0 {
                    Standing::SoldOut
                } else if treasury.gold < gold {
                    Standing::TooDear
                } else {
                    Standing::Ready
                };
                offers.push(Offer {
                    deal: Deal::Buy(rate.kind),
                    amount,
                    rate: rate.buy,
                    gold,
                    have: left,
                    standing,
                });
            }
            if rate.sell > 0 {
                let have = treasury.mana(rate.kind);
                let amount = if have == 0 { LOT } else { have.min(LOT) };
                offers.push(Offer {
                    deal: Deal::Sell(rate.kind),
                    amount,
                    rate: rate.sell,
                    gold: amount.saturating_mul(rate.sell),
                    have,
                    standing: if have == 0 {
                        Standing::NoMana
                    } else {
                        Standing::Ready
                    },
                });
            }
        }
        offers
    }

    /// Makes `deal` with `treasury`: a purchase takes the gold and adds the mana, a sale
    /// takes the mana and adds the gold, and the market's stock changes the other way.
    /// `None` if the market does not offer it; nothing changes unless it stands
    /// [`Standing::Ready`].
    pub fn trade(
        &mut self,
        deal: Deal,
        treasury: &mut Treasury,
    ) -> Option<Result<Offer, Standing>> {
        let offer = self
            .offers(treasury)
            .into_iter()
            .find(|offer| offer.deal == deal)?;
        if offer.standing != Standing::Ready {
            return Some(Err(offer.standing));
        }
        let index = self
            .rates
            .iter()
            .position(|rate| rate.kind == deal.kind())?;
        let left = &mut self.left[index];
        match deal {
            Deal::Buy(kind) => {
                treasury.gold -= offer.gold;
                treasury.add(Treasury::of_mana(kind, offer.amount));
                *left -= offer.amount;
            }
            Deal::Sell(kind) => {
                if !treasury.spend_mana(kind, offer.amount) {
                    return Some(Err(Standing::NoMana));
                }
                treasury.add(Treasury::of_gold(offer.gold));
                *left = left.saturating_add(offer.amount);
            }
        }
        Some(Ok(offer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market() -> Market {
        Market::new(
            (3, 4),
            [
                Rate {
                    kind: Mana::Dawn,
                    buy: 10,
                    sell: 5,
                    stock: 15,
                },
                Rate {
                    kind: Mana::Ash,
                    buy: 0,
                    sell: 6,
                    stock: 0,
                },
            ],
        )
    }

    #[test]
    fn a_market_offers_what_the_map_gives_it() {
        let mut treasury = Treasury::of_gold(1000);
        treasury.add(Treasury::of_mana(Mana::Ash, 4));
        let offers = market().offers(&treasury);
        let deals: Vec<Deal> = offers.iter().map(|offer| offer.deal).collect();
        // Ash mana is bought from the player only.
        assert_eq!(
            deals,
            [
                Deal::Buy(Mana::Dawn),
                Deal::Sell(Mana::Dawn),
                Deal::Sell(Mana::Ash)
            ]
        );
        assert_eq!((offers[0].amount, offers[0].gold), (LOT, 100));
        assert_eq!(offers[1].standing, Standing::NoMana);
        // Less than a lot sells whole.
        assert_eq!((offers[2].amount, offers[2].gold), (4, 24));
        assert_eq!(offers[2].standing, Standing::Ready);
    }

    #[test]
    fn buying_takes_gold_and_the_stock_and_a_week_brings_it_back() {
        let mut market = market();
        let mut treasury = Treasury::of_gold(1000);
        let bought = market.trade(Deal::Buy(Mana::Dawn), &mut treasury).unwrap();
        assert_eq!(bought.unwrap().gold, 100);
        assert_eq!((treasury.gold, treasury.mana(Mana::Dawn)), (900, 10));
        // The last 5 of the stock, then nothing.
        let bought = market.trade(Deal::Buy(Mana::Dawn), &mut treasury).unwrap();
        assert_eq!(bought.unwrap().amount, 5);
        assert_eq!((treasury.gold, treasury.mana(Mana::Dawn)), (850, 15));
        assert_eq!(
            market.trade(Deal::Buy(Mana::Dawn), &mut treasury),
            Some(Err(Standing::SoldOut))
        );
        assert_eq!(treasury.gold, 850);
        market.restock();
        assert_eq!(market.left().next(), Some((Mana::Dawn, 15)));
    }

    #[test]
    fn selling_takes_mana_and_it_joins_the_stock() {
        let mut market = market();
        let mut treasury = Treasury::of_mana(Mana::Dawn, 30);
        let sold = market.trade(Deal::Sell(Mana::Dawn), &mut treasury).unwrap();
        assert_eq!(sold.unwrap().gold, 50);
        assert_eq!((treasury.gold, treasury.mana(Mana::Dawn)), (50, 20));
        assert_eq!(market.left().next(), Some((Mana::Dawn, 25)));
        // A new week leaves a larger stock as it is.
        market.restock();
        assert_eq!(market.left().next(), Some((Mana::Dawn, 25)));
        // The market neither sells Ash mana nor takes a deal it does not offer.
        assert_eq!(market.trade(Deal::Buy(Mana::Ash), &mut treasury), None);
    }

    #[test]
    fn nothing_changes_for_a_deal_that_cannot_be_made() {
        let mut market = market();
        let mut poor = Treasury::of_gold(99);
        assert_eq!(
            market.trade(Deal::Buy(Mana::Dawn), &mut poor),
            Some(Err(Standing::TooDear))
        );
        assert_eq!(
            market.trade(Deal::Sell(Mana::Ash), &mut poor),
            Some(Err(Standing::NoMana))
        );
        assert_eq!((poor.gold, poor.mana(Mana::Dawn)), (99, 0));
        assert_eq!(market.left().next(), Some((Mana::Dawn, 15)));
    }

    #[test]
    fn a_market_never_pays_more_than_it_asks_nor_trades_a_kind_twice() {
        let rate = Rate {
            kind: Mana::Dawn,
            buy: 8,
            sell: 12,
            stock: 10,
        };
        let market = Market::new((0, 0), [rate, Rate { buy: 1, ..rate }]);
        let offers = market.offers(&Treasury::of_mana(Mana::Dawn, 10));
        assert_eq!(offers.len(), 2);
        assert_eq!((offers[0].rate, offers[1].rate), (8, 8));
    }

    #[test]
    fn a_save_sets_the_stock_of_the_kinds_it_names() {
        let market = market().with_left(|kind| (kind == Mana::Dawn).then_some(3));
        let left: Vec<(Mana, u32)> = market.left().collect();
        assert_eq!(left, [(Mana::Dawn, 3), (Mana::Ash, 0)]);
    }
}
