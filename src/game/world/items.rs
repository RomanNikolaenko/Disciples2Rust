//! Items a hero carries (docs/design.md, "Items"): its gear.
//!
//! A hero wears up to one weapon, one armor and two amulets, one in each of its four
//! [`PLACES`]; an item works only while worn. Everything else it carries lies in its
//! bag, which has no bottom. Each item gives one [`Boost`]: the hero's damage, health,
//! armor or initiative in battle, its movement on the map or its squad's leadership.
//!
//! Potions and scrolls are supplies instead: never worn, they wait in the bag until
//! the hero uses one up in battle (see [`super::battle::Effect`]); a healing potion
//! may also be drunk on the map, by the hero or anyone in its squad.
//!
//! Items come as trophies: a figure the map gives items to wears what it has places
//! for and carries the rest, and when its whole squad falls the winner's hero takes
//! all of them (see `super::figure::Figure::take_trophies`).
//!
//! Merchants on the map sell items for their price in gold and buy them for less (see
//! `super::merchants`).
//!
//! The items and their numbers are starting values to tune (*defaults* in
//! docs/design.md); the texts players read repeat them.

use super::battle::{Effect, Fighter, Lasting};
use super::path;
use super::skills::more;

/// Refused taking off (or swapping out) an item whose leadership the squad needs.
pub const NO_LEADERSHIP: &str = "The squad needs the leadership it gives";
/// Refused using an item on the map other than a healing potion.
pub const IN_BATTLE_ONLY: &str = "It is used in battle only";
/// Refused healing a fighter that is whole.
pub const WHOLE: &str = "Already at full health";

/// What kind of place an item is worn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Weapon,
    Armor,
    Amulet,
}

impl Slot {
    pub fn name(self) -> &'static str {
        match self {
            Slot::Weapon => "Weapon",
            Slot::Armor => "Armor",
            Slot::Amulet => "Amulet",
        }
    }
}

/// The places a hero wears items in, in the order its equipment screen shows them.
pub const PLACES: [Slot; 4] = [Slot::Weapon, Slot::Armor, Slot::Amulet, Slot::Amulet];

/// What a worn item gives its hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boost {
    /// The hero's damage and healing, percent more.
    Strength(u32),
    /// The hero's whole health, percent more.
    Health(u32),
    /// The hero takes this many percent less damage from blows.
    Armor(u32),
    /// The hero's initiative, percent more.
    Initiative(u32),
    /// Movement points more each turn.
    Moves(u32),
    /// The squad's leadership, more.
    Leadership(u32),
}

/// What an item is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// Worn in a place of this slot, it gives this boost.
    Worn(Slot, Boost),
    /// Used up: a potion or a scroll (see [`Effect::on_foes`]).
    Supply(Effect),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Item {
    /// How maps and saves name it.
    pub key: &'static str,
    pub name: &'static str,
    /// What a merchant asks for it, in gold (see `super::merchants`).
    pub price: u32,
    pub kind: Use,
}

impl Item {
    /// The slot it is worn in; `None` for a supply.
    pub fn slot(&self) -> Option<Slot> {
        match self.kind {
            Use::Worn(slot, _) => Some(slot),
            Use::Supply(_) => None,
        }
    }

    /// What it is, as players read it: its slot, "Potion" or "Scroll".
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            Use::Worn(slot, _) => slot.name(),
            Use::Supply(effect) if effect.on_foes() => "Scroll",
            Use::Supply(_) => "Potion",
        }
    }
}

/// How long a potion's might or ward lasts: its fighter's next this many turns.
const POTION_TURNS: u32 = 3;

pub static ITEMS: [Item; 15] = [
    Item {
        key: "tempered_sword",
        name: "Tempered Sword",
        price: 150,
        kind: Use::Worn(Slot::Weapon, Boost::Strength(15)),
    },
    Item {
        key: "dawnsteel_blade",
        name: "Dawnsteel Blade",
        price: 400,
        kind: Use::Worn(Slot::Weapon, Boost::Strength(30)),
    },
    Item {
        key: "riveted_hauberk",
        name: "Riveted Hauberk",
        price: 150,
        kind: Use::Worn(Slot::Armor, Boost::Health(15)),
    },
    Item {
        key: "bastion_plate",
        name: "Bastion Plate",
        price: 300,
        kind: Use::Worn(Slot::Armor, Boost::Armor(15)),
    },
    Item {
        key: "wayfarer_charm",
        name: "Wayfarer's Charm",
        price: 250,
        kind: Use::Worn(Slot::Amulet, Boost::Moves(2 * path::STRAIGHT)),
    },
    Item {
        key: "quickening_locket",
        name: "Quickening Locket",
        price: 200,
        kind: Use::Worn(Slot::Amulet, Boost::Initiative(15)),
    },
    Item {
        key: "seal_of_command",
        name: "Seal of Command",
        price: 350,
        kind: Use::Worn(Slot::Amulet, Boost::Leadership(1)),
    },
    Item {
        key: "warding_stone",
        name: "Warding Stone",
        price: 200,
        kind: Use::Worn(Slot::Amulet, Boost::Armor(10)),
    },
    Item {
        key: "healing_draught",
        name: "Healing Draught",
        price: 50,
        kind: Use::Supply(Effect::Heal(50)),
    },
    Item {
        key: "purifying_draught",
        name: "Purifying Draught",
        price: 40,
        kind: Use::Supply(Effect::Cleanse),
    },
    Item {
        key: "draught_of_might",
        name: "Draught of Might",
        price: 75,
        kind: Use::Supply(Effect::Might(Lasting {
            amount: 25,
            turns: POTION_TURNS,
        })),
    },
    Item {
        key: "stoneskin_draught",
        name: "Stoneskin Draught",
        price: 75,
        kind: Use::Supply(Effect::Ward(Lasting {
            amount: 30,
            turns: POTION_TURNS,
        })),
    },
    Item {
        key: "scroll_of_fire",
        name: "Scroll of Fire",
        price: 100,
        kind: Use::Supply(Effect::Fire(45)),
    },
    Item {
        key: "scroll_of_storm",
        name: "Scroll of Storm",
        price: 150,
        kind: Use::Supply(Effect::Storm(25)),
    },
    Item {
        key: "scroll_of_binding",
        name: "Scroll of Binding",
        price: 120,
        kind: Use::Supply(Effect::Bind),
    },
];

/// The item maps and saves call `key`.
pub fn named(key: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.key == key)
}

/// The supply that does `effect` (no two do the same).
pub fn supplying(effect: Effect) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.kind == Use::Supply(effect))
}

/// What a hero wears and carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gear {
    /// Per place of [`PLACES`]: the item worn there.
    worn: [Option<&'static Item>; PLACES.len()],
    bag: Vec<&'static Item>,
}

impl Gear {
    pub fn worn(&self) -> &[Option<&'static Item>; PLACES.len()] {
        &self.worn
    }

    pub fn bag(&self) -> &[&'static Item] {
        &self.bag
    }

    /// Puts `item` in the bag.
    pub fn carry(&mut self, item: &'static Item) {
        self.bag.push(item);
    }

    /// Puts `item` on if a place for it is free, else in the bag (a supply always).
    pub fn give(&mut self, item: &'static Item) {
        match item.slot().and_then(|slot| self.free_place(slot)) {
            Some(place) => self.worn[place] = Some(item),
            None => self.bag.push(item),
        }
    }

    /// Puts on the bag's item at `index`, in a free place of its slot, else in the
    /// first; the item worn there takes its place in the bag. Returns the place, `None`
    /// if the bag has no such item or it is a supply.
    pub fn wear(&mut self, index: usize) -> Option<usize> {
        let item = *self.bag.get(index)?;
        let slot = item.slot()?;
        let place = self
            .free_place(slot)
            .or_else(|| PLACES.iter().position(|&place| place == slot))?;
        match self.worn[place].replace(item) {
            Some(was) => self.bag[index] = was,
            None => {
                self.bag.remove(index);
            }
        }
        Some(place)
    }

    /// Takes the item worn at `place` off into the bag's end; `false` if none is worn
    /// there.
    pub fn take_off(&mut self, place: usize) -> bool {
        match self.worn.get_mut(place).and_then(Option::take) {
            Some(item) => {
                self.bag.push(item);
                true
            }
            None => false,
        }
    }

    /// What the supplies in the bag do, in the bag's order: what its hero takes into
    /// battle to use up.
    pub fn supplies(&self) -> Vec<Effect> {
        self.bag
            .iter()
            .filter_map(|item| match item.kind {
                Use::Supply(effect) => Some(effect),
                Use::Worn(..) => None,
            })
            .collect()
    }

    /// Takes out of the bag the first supply that does `effect`, used up; `false` if
    /// there is none.
    pub fn use_up(&mut self, effect: Effect) -> bool {
        match self
            .bag
            .iter()
            .position(|item| item.kind == Use::Supply(effect))
        {
            Some(index) => {
                self.bag.remove(index);
                true
            }
            None => false,
        }
    }

    /// Takes the bag's item at `index` out, used up; `None` if there is none.
    pub fn take(&mut self, index: usize) -> Option<&'static Item> {
        (index < self.bag.len()).then(|| self.bag.remove(index))
    }

    /// Everything, worn then carried, leaving nothing.
    pub fn take_all(&mut self) -> Vec<&'static Item> {
        let mut all: Vec<_> = self.worn.iter_mut().filter_map(Option::take).collect();
        all.append(&mut self.bag);
        all
    }

    fn free_place(&self, slot: Slot) -> Option<usize> {
        PLACES
            .iter()
            .zip(&self.worn)
            .position(|(&place, worn)| place == slot && worn.is_none())
    }

    /// The sum of what the worn items give of one boost.
    fn sum(&self, of: impl Fn(Boost) -> Option<u32>) -> u32 {
        self.worn
            .iter()
            .flatten()
            .filter_map(|item| match item.kind {
                Use::Worn(_, boost) => of(boost),
                Use::Supply(_) => None,
            })
            .sum()
    }

    pub fn strength(&self) -> u32 {
        self.sum(|boost| match boost {
            Boost::Strength(percent) => Some(percent),
            _ => None,
        })
    }

    pub fn health(&self) -> u32 {
        self.sum(|boost| match boost {
            Boost::Health(percent) => Some(percent),
            _ => None,
        })
    }

    pub fn armor(&self) -> u32 {
        self.sum(|boost| match boost {
            Boost::Armor(percent) => Some(percent),
            _ => None,
        })
    }

    pub fn initiative(&self) -> u32 {
        self.sum(|boost| match boost {
            Boost::Initiative(percent) => Some(percent),
            _ => None,
        })
    }

    pub fn moves(&self) -> u32 {
        self.sum(|boost| match boost {
            Boost::Moves(points) => Some(points),
            _ => None,
        })
    }

    pub fn leadership(&self) -> u32 {
        self.sum(|boost| match boost {
            Boost::Leadership(more) => Some(more),
            _ => None,
        })
    }
}

/// A hero wearing `gear`, in battle: its damage, healing, whole health, initiative and
/// armor. Like [`super::skills::strengthen`], the caller gives it the health it has.
pub fn strengthen(fighter: &mut Fighter, gear: &Gear) {
    let strength = gear.strength();
    fighter.damage = fighter.damage.map(|damage| more(damage, strength));
    if let Some(super::battle::Aid::Heal(amount)) = fighter.aid {
        fighter.aid = Some(super::battle::Aid::Heal(more(amount, strength)));
    }
    fighter.max_health = more(fighter.max_health, gear.health());
    fighter.initiative = more(fighter.initiative, gear.initiative());
    fighter.armor += gear.armor();
}

/// `health` out of a whole `before`, as the whole becomes `after`: the same share,
/// rounded to the nearest (so putting an item on and off again gives back what it
/// was), at least 1 if it was.
pub fn rescaled(health: u32, before: u32, after: u32) -> u32 {
    if before == 0 || health == 0 {
        return health.min(after);
    }
    let share = (u64::from(health) * u64::from(after) + u64::from(before) / 2) / u64::from(before);
    (share as u32).clamp(1, after.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::battle::Side;
    use crate::game::world::figure::PALADIN;
    use crate::game::world::squad::Cell;

    fn item(key: &str) -> &'static Item {
        named(key).expect("a known item")
    }

    #[test]
    fn items_are_named_once_and_found_by_name() {
        for (index, known) in ITEMS.iter().enumerate() {
            assert!(std::ptr::eq(item(known.key), known));
            assert!(ITEMS[..index].iter().all(|other| other.key != known.key));
            assert!(
                crate::game::locale::is_translated(known.name),
                "{}",
                known.name
            );
        }
        for slot in [Slot::Weapon, Slot::Armor, Slot::Amulet] {
            assert!(crate::game::locale::is_translated(slot.name()));
            assert!(
                ITEMS.iter().any(|item| item.slot() == Some(slot)),
                "{slot:?}"
            );
        }
        for known in &ITEMS {
            assert!(crate::game::locale::is_translated(known.kind_name()));
            if let Use::Supply(effect) = known.kind {
                assert!(std::ptr::eq(supplying(effect).expect("its supply"), known));
            }
        }
        for reason in [NO_LEADERSHIP, IN_BATTLE_ONLY, WHOLE] {
            assert!(crate::game::locale::is_translated(reason), "{reason}");
        }
        assert_eq!(named("excalibur"), None);
    }

    #[test]
    fn given_items_are_worn_where_a_place_is_free_and_carried_otherwise() {
        let mut gear = Gear::default();
        for key in [
            "tempered_sword",
            "dawnsteel_blade",
            "wayfarer_charm",
            "warding_stone",
            "seal_of_command",
        ] {
            gear.give(item(key));
        }
        assert_eq!(
            gear.worn(),
            &[
                Some(item("tempered_sword")),
                None,
                Some(item("wayfarer_charm")),
                Some(item("warding_stone")),
            ]
        );
        assert_eq!(
            gear.bag(),
            [item("dawnsteel_blade"), item("seal_of_command")]
        );
        assert_eq!(gear.moves(), 2 * path::STRAIGHT);
        assert_eq!(gear.armor(), 10);
        assert_eq!(gear.strength(), 15);
        assert_eq!(gear.leadership(), 0, "a carried item gives nothing");
    }

    #[test]
    fn wearing_swaps_with_what_was_worn_and_taking_off_carries_it() {
        let mut gear = Gear::default();
        gear.give(item("tempered_sword"));
        gear.carry(item("riveted_hauberk"));
        gear.carry(item("dawnsteel_blade"));
        // Into the free armor place: it leaves the bag.
        assert_eq!(gear.wear(0), Some(1));
        assert_eq!(gear.bag(), [item("dawnsteel_blade")]);
        // Onto the worn sword: the sword takes the blade's place in the bag.
        assert_eq!(gear.wear(0), Some(0));
        assert_eq!(gear.worn()[0], Some(item("dawnsteel_blade")));
        assert_eq!(gear.bag(), [item("tempered_sword")]);
        assert_eq!(gear.wear(5), None);
        // Off into the bag's end; nothing more to take off there.
        assert!(gear.take_off(1));
        assert!(!gear.take_off(1));
        assert!(!gear.take_off(9));
        assert_eq!(
            gear.bag(),
            [item("tempered_sword"), item("riveted_hauberk")]
        );
        // Both amulet places fill before one is swapped: the first.
        for key in ["seal_of_command", "warding_stone", "quickening_locket"] {
            gear.carry(item(key));
        }
        assert_eq!(gear.wear(2), Some(2));
        assert_eq!(gear.wear(2), Some(3));
        assert_eq!(gear.wear(2), Some(2));
        assert_eq!(gear.bag().last(), Some(&item("seal_of_command")));
        // All of it, worn first.
        let all = gear.take_all();
        assert_eq!(all.len(), 6);
        assert_eq!(all[0], item("dawnsteel_blade"));
        assert_eq!(gear, Gear::default());
    }

    #[test]
    fn supplies_are_carried_never_worn_and_used_up_one_at_a_time() {
        let heal = Effect::Heal(50);
        let mut gear = Gear::default();
        for key in ["healing_draught", "warding_stone", "scroll_of_fire"] {
            gear.give(item(key));
        }
        gear.carry(item("healing_draught"));
        assert_eq!(gear.worn()[2], Some(item("warding_stone")));
        assert_eq!(gear.supplies(), [heal, Effect::Fire(45), heal]);
        assert_eq!(gear.wear(0), None, "a potion is not worn");
        assert_eq!(gear.armor(), 10, "a supply gives no boost");
        assert!(gear.use_up(heal));
        assert_eq!(gear.supplies(), [Effect::Fire(45), heal]);
        assert!(!gear.use_up(Effect::Bind));
        assert_eq!(gear.take(1), Some(item("healing_draught")));
        assert_eq!(gear.take(1), None);
        assert_eq!(gear.bag(), [item("scroll_of_fire")]);
        // Potions go to the user's own side, scrolls to the enemy.
        assert_eq!(item("healing_draught").kind_name(), "Potion");
        assert_eq!(item("scroll_of_binding").kind_name(), "Scroll");
        assert_eq!(item("bastion_plate").kind_name(), "Armor");
    }

    #[test]
    fn worn_items_strengthen_their_hero_in_battle() {
        let mut gear = Gear::default();
        for key in ["dawnsteel_blade", "riveted_hauberk", "quickening_locket"] {
            gear.give(item(key));
        }
        gear.give(item("warding_stone"));
        let plain = Fighter::of(&PALADIN, 1, Side::Player, Cell::FRONT_MIDDLE, 1);
        let mut geared = plain.clone();
        strengthen(&mut geared, &gear);
        assert_eq!(geared.damage, plain.damage.map(|damage| more(damage, 30)));
        assert_eq!(geared.max_health, more(plain.max_health, 15));
        assert_eq!(geared.initiative, more(plain.initiative, 15));
        assert_eq!(geared.armor, plain.armor + 10);
        assert_eq!(
            geared.health, plain.health,
            "the caller gives it its health"
        );
    }

    #[test]
    fn health_keeps_its_share_as_the_whole_changes() {
        assert_eq!(rescaled(100, 100, 115), 115);
        assert_eq!(rescaled(115, 115, 100), 100);
        // On and off again gives back what it was, for any health.
        for health in 1..=100 {
            let on = rescaled(health, 100, 115);
            assert_eq!(rescaled(on, 115, 100), health, "{health}");
        }
        assert_eq!(rescaled(1, 1000, 10), 1, "a standing hero keeps standing");
        assert_eq!(rescaled(0, 100, 115), 0);
    }
}
