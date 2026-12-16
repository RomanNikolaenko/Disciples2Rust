//! Spells (docs/design.md "Spells"): the faction's spell book. Its ruler learns them,
//! paying the faction's mana, at most one a turn, each known at once; the spells of the
//! second level wait for the capital's Mage Tower (see [`super::buildings`]). Casting them
//! on the map comes with the next step; each spell already says what it will do and what
//! a cast costs.
//!
//! The spells, their names and numbers are starting values (*defaults*).

use super::buildings::{self, Building, Buildings};
use super::economy::{Mana, Treasury};

/// The highest level of spells (tests hold the book and the buildings to it).
#[cfg(test)]
pub const TOP_LEVEL: u32 = 2;

/// What a spell does once cast on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellEffect {
    /// This much damage to each fighter of an enemy squad.
    Strike(u32),
    /// This much health back to each fighter of a squad of the caster's.
    Mend(u32),
    /// A squad of the caster's takes this share (percent) less damage until the caster's
    /// next turn.
    Ward(u32),
    /// The fog of war lifts this many tiles around the tile it is cast on.
    Reveal(u32),
}

/// One spell of a faction's book.
#[derive(Debug)]
pub struct Spell {
    /// Its name in saves.
    pub key: &'static str,
    /// The English name, a key into the interface languages.
    pub name: &'static str,
    /// From 1 to [`TOP_LEVEL`]; past the first, a building has to open it.
    pub level: u32,
    /// The mana it is learned and cast with.
    pub mana: Mana,
    /// The mana learning it costs.
    pub learn: u32,
    /// The mana a cast costs.
    pub cast: u32,
    pub effect: SpellEffect,
}

// Spells are told apart by their key, the name saves keep.
impl PartialEq for Spell {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Spell {}

pub static SUNLANCE: Spell = Spell {
    key: "sunlance",
    name: "Sunlance",
    level: 1,
    mana: Mana::Dawn,
    learn: 20,
    cast: 10,
    effect: SpellEffect::Strike(25),
};

pub static HEALING_LIGHT: Spell = Spell {
    key: "healing_light",
    name: "Healing Light",
    level: 1,
    mana: Mana::Dawn,
    learn: 20,
    cast: 10,
    effect: SpellEffect::Mend(40),
};

pub static MORNING_CLARITY: Spell = Spell {
    key: "morning_clarity",
    name: "Morning Clarity",
    level: 1,
    mana: Mana::Dawn,
    learn: 15,
    cast: 5,
    effect: SpellEffect::Reveal(5),
};

pub static SHIELD_OF_FIRST_LIGHT: Spell = Spell {
    key: "shield_of_first_light",
    name: "Shield of First Light",
    level: 2,
    mana: Mana::Dawn,
    learn: 40,
    cast: 20,
    effect: SpellEffect::Ward(25),
};

pub static RADIANT_JUDGEMENT: Spell = Spell {
    key: "radiant_judgement",
    name: "Radiant Judgement",
    level: 2,
    mana: Mana::Dawn,
    learn: 50,
    cast: 25,
    effect: SpellEffect::Strike(50),
};

/// The Order of Dawn's spells, by level.
pub static BOOK: [&Spell; 5] = [
    &SUNLANCE,
    &HEALING_LIGHT,
    &MORNING_CLARITY,
    &SHIELD_OF_FIRST_LIGHT,
    &RADIANT_JUDGEMENT,
];

/// The spell of [`BOOK`] saves call `key`.
pub fn named(key: &str) -> Option<&'static Spell> {
    BOOK.into_iter().find(|spell| spell.key == key)
}

/// Where a spell stands for the faction, as its book tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Known,
    /// It can be learned now.
    Ready,
    /// This building has to stand first.
    Needs(&'static Building),
    /// A spell was learned this turn already.
    NextTurn,
    /// The treasury holds less of its mana than learning it costs.
    TooDear,
}

/// The spells the faction knows, and whether one was learned this turn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spellbook {
    known: Vec<&'static Spell>,
    learned_this_turn: bool,
}

impl Spellbook {
    pub fn knows(&self, spell: &'static Spell) -> bool {
        self.known.contains(&spell)
    }

    /// Whether a spell was learned this turn.
    pub fn learned_this_turn(&self) -> bool {
        self.learned_this_turn
    }

    /// Where `spell` stands with the capital's `buildings` and `treasury`.
    pub fn standing(
        &self,
        spell: &'static Spell,
        buildings: &Buildings,
        treasury: &Treasury,
    ) -> Standing {
        if self.knows(spell) {
            Standing::Known
        } else if let Some(building) =
            buildings::opening_spells(spell.level).filter(|_| !buildings.opens_spells(spell.level))
        {
            Standing::Needs(building)
        } else if self.learned_this_turn {
            Standing::NextTurn
        } else if treasury.mana(spell.mana) < spell.learn {
            Standing::TooDear
        } else {
            Standing::Ready
        }
    }

    /// Learns `spell`, paid from `treasury`, if it is [`Standing::Ready`]; otherwise
    /// says why not and changes nothing.
    pub fn learn(
        &mut self,
        spell: &'static Spell,
        buildings: &Buildings,
        treasury: &mut Treasury,
    ) -> Result<(), Standing> {
        match self.standing(spell, buildings, treasury) {
            Standing::Ready => {
                // Ready means the treasury holds enough.
                let paid = treasury.spend_mana(spell.mana, spell.learn);
                debug_assert!(paid);
                self.known.push(spell);
                self.learned_this_turn = true;
                Ok(())
            }
            other => Err(other),
        }
    }

    /// The faction begins a turn: a spell may be learned again.
    pub fn new_turn(&mut self) {
        self.learned_this_turn = false;
    }

    /// The keys of the spells known, as a save keeps them.
    pub fn keys(&self) -> Vec<String> {
        self.known
            .iter()
            .map(|spell| spell.key.to_owned())
            .collect()
    }

    /// The spells a save names (a name this game does not know is reported and left out,
    /// and so is one named twice).
    pub fn saved(keys: &[String], learned_this_turn: bool) -> Self {
        let mut book = Self {
            known: Vec::new(),
            learned_this_turn,
        };
        for key in keys {
            match named(key) {
                Some(spell) if !book.knows(spell) => book.known.push(spell),
                Some(_) => {}
                None => tracing::warn!(spell = %key, "a save names an unknown spell"),
            }
        }
        book
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::buildings::MAGE_TOWER;

    fn dawn(amount: u32) -> Treasury {
        Treasury::of_mana(Mana::Dawn, amount)
    }

    #[test]
    fn a_spell_costs_its_mana_and_one_is_learned_a_turn() {
        let mut book = Spellbook::default();
        let buildings = Buildings::default();
        let mut treasury = dawn(SUNLANCE.learn - 1);
        assert_eq!(
            book.standing(&SUNLANCE, &buildings, &treasury),
            Standing::TooDear
        );
        assert_eq!(
            book.learn(&SUNLANCE, &buildings, &mut treasury),
            Err(Standing::TooDear)
        );
        assert_eq!(
            treasury.mana(Mana::Dawn),
            SUNLANCE.learn - 1,
            "nothing paid"
        );
        treasury = dawn(SUNLANCE.learn + HEALING_LIGHT.learn);
        treasury.gold = 500;
        assert_eq!(book.learn(&SUNLANCE, &buildings, &mut treasury), Ok(()));
        assert_eq!(treasury.mana(Mana::Dawn), HEALING_LIGHT.learn);
        assert_eq!(treasury.gold, 500, "spells cost no gold");
        assert!(book.knows(&SUNLANCE) && book.learned_this_turn());
        assert_eq!(
            book.learn(&SUNLANCE, &buildings, &mut treasury),
            Err(Standing::Known)
        );
        // The next one waits for the next turn, even with the mana there.
        assert_eq!(
            book.learn(&HEALING_LIGHT, &buildings, &mut treasury),
            Err(Standing::NextTurn)
        );
        book.new_turn();
        assert_eq!(
            book.learn(&HEALING_LIGHT, &buildings, &mut treasury),
            Ok(())
        );
        assert_eq!(treasury.mana(Mana::Dawn), 0);
    }

    #[test]
    fn the_second_level_waits_for_the_mage_tower() {
        let mut book = Spellbook::default();
        let mut buildings = Buildings::default();
        let mut treasury = dawn(1_000);
        treasury.gold = MAGE_TOWER.price;
        assert_eq!(
            book.learn(&RADIANT_JUDGEMENT, &buildings, &mut treasury),
            Err(Standing::Needs(&MAGE_TOWER))
        );
        assert_eq!(treasury.mana(Mana::Dawn), 1_000);
        // A missing tower tells before a spell learned this turn or too little mana.
        book.learned_this_turn = true;
        assert_eq!(
            book.standing(&SHIELD_OF_FIRST_LIGHT, &buildings, &dawn(0)),
            Standing::Needs(&MAGE_TOWER)
        );
        book.new_turn();
        buildings.build(&MAGE_TOWER, &mut treasury).unwrap();
        assert_eq!(
            book.learn(&RADIANT_JUDGEMENT, &buildings, &mut treasury),
            Ok(())
        );
        assert_eq!(treasury.mana(Mana::Dawn), 1_000 - RADIANT_JUDGEMENT.learn);
    }

    #[test]
    fn saves_keep_the_spells_by_name() {
        let mut book = Spellbook::default();
        book.learn(&MORNING_CLARITY, &Buildings::default(), &mut dawn(100))
            .unwrap();
        let keys = book.keys();
        assert_eq!(keys, ["morning_clarity"]);
        assert_eq!(Spellbook::saved(&keys, true), book);
        let odd = [
            "fireball".to_owned(),
            "morning_clarity".into(),
            "morning_clarity".into(),
        ];
        let read = Spellbook::saved(&odd, false);
        assert_eq!(
            read.keys(),
            ["morning_clarity"],
            "unknown and doubled names left out"
        );
        assert!(!read.learned_this_turn());
    }

    #[test]
    fn every_spell_is_named_translated_and_in_level_order() {
        let mut level = 1;
        for spell in BOOK {
            assert_eq!(named(spell.key), Some(spell));
            assert!(
                crate::game::locale::is_translated(spell.name),
                "{}",
                spell.key
            );
            assert!(
                (level..=TOP_LEVEL).contains(&spell.level),
                "{} is out of order",
                spell.key
            );
            level = spell.level;
            assert!(spell.learn > 0 && spell.cast > 0, "{}", spell.key);
            assert!(
                spell.level == 1 || buildings::opening_spells(spell.level).is_some(),
                "a building opens {}",
                spell.key
            );
        }
        assert_eq!(level, TOP_LEVEL, "the book reaches the top level");
    }
}
