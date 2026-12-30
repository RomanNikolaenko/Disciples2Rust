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
//! The items and their numbers are in `assets/data/items.toml` (see [`super::data`]):
//! starting values to tune (*defaults* in docs/design.md).

use serde::Deserialize;

use super::battle::{Effect, Fighter};
use super::data;
use super::path;
use super::skills::more;

/// Refused taking off (or swapping out) an item whose leadership the squad needs.
pub const NO_LEADERSHIP: &str = "The squad needs the leadership it gives";
/// Refused using an item on the map other than a healing potion.
pub const IN_BATTLE_ONLY: &str = "It is used in battle only";
/// Refused healing a fighter that is whole.
pub const WHOLE: &str = "Already at full health";

/// How many supplies a hero takes into battle, each of its own kind (the owner,
/// 2026-12-29: one there is in a single copy).
pub const SOCKETS: usize = 2;

/// What kind of place an item is worn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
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

/// The places a hero wears items in.
pub const PLACES: [Slot; 4] = [Slot::Weapon, Slot::Armor, Slot::Amulet, Slot::Amulet];

/// What a worn item gives its hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Boost {
    /// The hero's damage and healing, percent more.
    Strength(u32),
    /// The hero's whole health, percent more.
    Health(u32),
    /// The hero takes this many percent less damage from blows.
    Armor(u32),
    /// The hero's initiative, percent more.
    Initiative(u32),
    /// Straight steps over open ground more each turn.
    Steps(u32),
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

/// Every item, as its file lists them.
pub fn all() -> &'static [Item] {
    &data::get().items
}

/// The item maps and saves call `key`.
pub fn named(key: &str) -> Option<&'static Item> {
    all().iter().find(|item| item.key == key)
}

/// The supply that does `effect` (no two do the same).
pub fn supplying(effect: Effect) -> Option<&'static Item> {
    all().iter().find(|item| item.kind == Use::Supply(effect))
}

/// What a player does with a hero's items, moving them about its window. A place is one of
/// [`PLACES`], an index one of the bag's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Puts on the bag's item, wherever it goes best (see [`Gear::wear`]).
    Wear(usize),
    /// Puts on the bag's item in this place; the item worn there takes its place in the
    /// bag.
    WearAt { index: usize, place: usize },
    /// Takes the item worn there off into the bag, before the one at `index` (past its
    /// end: into the end).
    TakeOff { place: usize, index: usize },
    /// Moves a worn item to another place of its slot, the one worn there to its own.
    Shift { from: usize, to: usize },
    /// Moves the bag's item to where another lies, or to the bag's end.
    Reorder { from: usize, to: usize },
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
        self.put_on(index, place);
        Some(place)
    }

    /// The bag's item at `index` goes on at `place`; the item worn there takes its place
    /// in the bag.
    fn put_on(&mut self, index: usize, place: usize) {
        match self.worn[place].replace(self.bag[index]) {
            Some(was) => self.bag[index] = was,
            None => {
                self.bag.remove(index);
            }
        }
    }

    /// Does `change`, if it can be done with what there is; whether it changed anything.
    pub fn change(&mut self, change: Change) -> bool {
        match change {
            Change::Wear(index) => self.wear(index).is_some(),
            Change::WearAt { index, place } => {
                let slot = self.bag.get(index).and_then(|item| item.slot());
                let fits = slot.is_some() && slot.as_ref() == PLACES.get(place);
                if fits {
                    self.put_on(index, place);
                }
                fits
            }
            Change::TakeOff { place, index } => {
                let taken = self.worn.get_mut(place).and_then(Option::take);
                if let Some(item) = taken {
                    self.bag.insert(index.min(self.bag.len()), item);
                }
                taken.is_some()
            }
            Change::Shift { from, to } => {
                let fits = from != to
                    && PLACES
                        .get(from)
                        .is_some_and(|slot| PLACES.get(to) == Some(slot))
                    && self.worn[from].is_some();
                if fits {
                    self.worn.swap(from, to);
                }
                fits
            }
            Change::Reorder { from, to } => {
                let to = to.min(self.bag.len().saturating_sub(1));
                let moves = from < self.bag.len() && from != to;
                if moves {
                    let item = self.bag.remove(from);
                    self.bag.insert(to, item);
                }
                moves
            }
        }
    }

    /// What its hero takes into battle to use up (what each does): the first kinds of
    /// supplies in the bag, one of each, as many as there are [`SOCKETS`] (so the player
    /// chooses them by what lies first); potions before scrolls.
    pub fn supplies(&self) -> Vec<Effect> {
        let mut taken: Vec<Effect> = Vec::new();
        for item in &self.bag {
            if let Use::Supply(effect) = item.kind
                && !taken.contains(&effect)
            {
                taken.push(effect);
            }
        }
        taken.truncate(SOCKETS);
        taken.sort_by_key(|effect| effect.on_foes());
        taken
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

    /// In movement points.
    pub fn moves(&self) -> u32 {
        self.sum(|boost| match boost {
            Boost::Steps(steps) => Some(steps * path::STRAIGHT),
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
    fighter.aid = (fighter.aid).map(|aid| aid.healing(|amount| more(amount, strength)));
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
        for (index, known) in all().iter().enumerate() {
            assert!(std::ptr::eq(item(known.key), known));
            assert!(all()[..index].iter().all(|other| other.key != known.key));
            assert!(
                crate::game::locale::is_translated(known.name),
                "{}",
                known.name
            );
        }
        for slot in [Slot::Weapon, Slot::Armor, Slot::Amulet] {
            assert!(crate::game::locale::is_translated(slot.name()));
            assert!(
                all().iter().any(|item| item.slot() == Some(slot)),
                "{slot:?}"
            );
        }
        for known in all() {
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
        let off = |place| Change::TakeOff { place, index: 9 };
        assert!(gear.change(off(1)));
        assert!(!gear.change(off(1)));
        assert!(!gear.change(off(9)));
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
    fn items_go_where_they_are_dragged_if_they_fit_there() {
        let [sword, stone, charm, seal] = [
            "tempered_sword",
            "warding_stone",
            "wayfarer_charm",
            "seal_of_command",
        ]
        .map(item);
        let mut gear = Gear::default();
        for item in [sword, stone, charm, seal] {
            gear.carry(item);
        }
        let on = |index, place| Change::WearAt { index, place };
        // A sword is no armor and no amulet, nor is there a fifth place or item.
        for (index, place) in [(0, 1), (0, 2), (1, 0), (0, 4), (4, 0)] {
            assert!(!gear.change(on(index, place)), "{index} at {place}");
        }
        // Into the second place though the first is free.
        assert!(gear.change(on(1, 3)));
        assert_eq!(gear.worn(), &[None, None, None, Some(stone)]);
        assert_eq!(gear.bag(), [sword, charm, seal]);
        // Onto another: that one comes to its place in the bag.
        assert!(gear.change(on(1, 3)));
        assert_eq!(gear.worn()[3], Some(charm));
        assert_eq!(gear.bag(), [sword, stone, seal]);
        // From one place to the other, and back over another.
        assert!(!gear.change(Change::Shift { from: 3, to: 0 }));
        assert!(!gear.change(Change::Shift { from: 2, to: 3 }), "none there");
        assert!(gear.change(Change::Shift { from: 3, to: 2 }));
        assert!(gear.change(on(2, 3)));
        assert!(gear.change(Change::Shift { from: 2, to: 3 }));
        assert_eq!(gear.worn(), &[None, None, Some(seal), Some(charm)]);
        // Off into the middle of the bag.
        assert!(gear.change(Change::TakeOff { place: 2, index: 1 }));
        assert_eq!(gear.bag(), [sword, seal, stone]);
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
        assert_eq!(gear.supplies(), [heal, Effect::Fire(45)], "one of each");
        assert_eq!(gear.wear(0), None, "a potion is not worn");
        assert_eq!(gear.armor(), 10, "a supply gives no boost");
        assert!(gear.use_up(heal));
        assert_eq!(gear.supplies(), [heal, Effect::Fire(45)], "the other one");
        gear.carry(item("purifying_draught"));
        assert_eq!(
            gear.supplies(),
            [heal, Effect::Fire(45)],
            "the first two kinds"
        );
        // Which are the first the player chooses.
        assert!(gear.change(Change::Reorder { from: 2, to: 0 }));
        assert_eq!(gear.supplies(), [Effect::Cleanse, Effect::Fire(45)]);
        assert!(gear.change(Change::Reorder { from: 1, to: 9 }));
        assert_eq!(gear.bag().last(), Some(&item("scroll_of_fire")));
        assert_eq!(gear.supplies(), [Effect::Cleanse, heal]);
        assert!(gear.change(Change::Reorder { from: 2, to: 0 }));
        assert!(gear.use_up(Effect::Cleanse));
        assert!(!gear.use_up(Effect::Bind));
        assert_eq!(gear.take(1), Some(item("healing_draught")));
        assert_eq!(gear.take(1), None);
        assert!(
            !gear.change(Change::Reorder { from: 0, to: 5 }),
            "it is alone"
        );
        assert!(!gear.change(Change::Reorder { from: 3, to: 0 }));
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
