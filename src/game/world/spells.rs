//! Spells (docs/design.md "Spells"): the faction's spell book. Its ruler learns them,
//! paying the faction's mana, at most one a turn, each known at once; the spells of the
//! second level wait for the capital's Mage Tower (see [`super::buildings`]).
//!
//! A known spell is cast on the map, on a tile the faction has seen: each spell once a
//! turn, paid in mana. Damage and healing reach the squad of the figure standing there
//! (a city's or the capital's garrison is out of reach), a leader and its units alike;
//! damage never leaves anyone below 1 health. A ward lasts until the caster's next turn
//! begins, and the fog lifts around the tile for good.
//!
//! A wizard's tower on the map (see `super::towers`) sells spells for gold, its own
//! faction's and neutral ones that are in no faction's book: of any level, without the
//! capital's buildings, as many a turn as the gold pays for. A neutral spell is cast
//! with the mana of the faction that knows it.
//!
//! The spells, their names and numbers are starting values (*defaults*).

use super::buildings::{self, Building, Buildings};
use super::economy::{Mana, Treasury};
use super::squad::Squad;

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
    /// From 1 to [`TOP_LEVEL`]; past the first, a building has to open it (in the book;
    /// a wizard's tower sells any level).
    pub level: u32,
    /// The mana it is learned and cast with: its faction's. `None` for a neutral spell,
    /// in no faction's book and only sold at wizard's towers: it is cast with the mana
    /// of the faction that knows it.
    pub mana: Option<Mana>,
    /// The mana learning it from the book costs (none for a neutral spell).
    pub learn: u32,
    /// The mana a cast costs.
    pub cast: u32,
    pub effect: SpellEffect,
    /// The gold a wizard's tower asks for it.
    pub price: u32,
}

impl Spell {
    /// The mana a cast of it takes for a faction whose own is `faction`.
    pub fn mana_for(&self, faction: Mana) -> Mana {
        self.mana.unwrap_or(faction)
    }
}

// Spells are told apart by their key, the name saves keep.
impl PartialEq for Spell {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Spell {}

/// What a spell is cast on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// The squad of an enemy figure.
    Foe,
    /// The squad of one of the caster's figures.
    Own,
    /// Any tile the caster has seen.
    Land,
}

impl Aim {
    /// What the player is asked to choose: English text, a key into the interface
    /// languages.
    pub fn prompt(self) -> &'static str {
        match self {
            Self::Foe => "Choose an enemy squad",
            Self::Own => "Choose a squad of yours",
            Self::Land => "Choose a tile",
        }
    }
}

impl SpellEffect {
    pub fn aim(self) -> Aim {
        match self {
            Self::Strike(_) => Aim::Foe,
            Self::Mend(_) | Self::Ward(_) => Aim::Own,
            Self::Reveal(_) => Aim::Land,
        }
    }
}

/// Why a cast does nothing at the tile it is aimed at (nothing is paid).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
    /// The tile lies under the fog of war.
    Hidden,
    NoFoe,
    NoOwn,
    /// Everyone of the squad is down to 1 health already.
    Unharmed,
    /// Everyone of the squad is whole already.
    Whole,
    /// The squad is warded as much already.
    Warded,
    /// The fog has lifted all around the tile already.
    Clear,
}

impl Miss {
    /// The English text, a key into the interface languages.
    pub fn text(self) -> &'static str {
        match self {
            Self::Hidden => "That tile lies under the fog of war",
            Self::NoFoe => "No enemy squad stands there",
            Self::NoOwn => "No squad of yours stands there",
            Self::Unharmed => "Nobody there can lose more health",
            Self::Whole => "Everyone in that squad is whole",
            Self::Warded => "That squad is warded already",
            Self::Clear => "The fog has lifted there already",
        }
    }
}

/// What a cast did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cast {
    /// The health the enemy squad lost together.
    Struck(u32),
    /// The health the squad regained together.
    Mended(u32),
    /// The share (percent) of damage the squad will not take.
    Warded(u32),
    Revealed,
}

/// Whether `effect` may be cast at a tile: `seen` by the caster, with a figure standing
/// there (`Some(true)` if it is the caster's) or nobody. What the cast then does to the
/// squad may still come to nothing ([`Miss::Unharmed`], [`Miss::Whole`],
/// [`Miss::Warded`]).
pub fn aim_at(effect: SpellEffect, seen: bool, standing: Option<bool>) -> Result<(), Miss> {
    if !seen {
        return Err(Miss::Hidden);
    }
    match (effect.aim(), standing) {
        (Aim::Land, _) | (Aim::Foe, Some(false)) | (Aim::Own, Some(true)) => Ok(()),
        (Aim::Foe, _) => Err(Miss::NoFoe),
        (Aim::Own, _) => Err(Miss::NoOwn),
    }
}

pub static SUNLANCE: Spell = Spell {
    key: "sunlance",
    name: "Sunlance",
    level: 1,
    mana: Some(Mana::Dawn),
    learn: 20,
    cast: 10,
    effect: SpellEffect::Strike(25),
    price: 150,
};

pub static HEALING_LIGHT: Spell = Spell {
    key: "healing_light",
    name: "Healing Light",
    level: 1,
    mana: Some(Mana::Dawn),
    learn: 20,
    cast: 10,
    effect: SpellEffect::Mend(40),
    price: 150,
};

pub static MORNING_CLARITY: Spell = Spell {
    key: "morning_clarity",
    name: "Morning Clarity",
    level: 1,
    mana: Some(Mana::Dawn),
    learn: 15,
    cast: 5,
    effect: SpellEffect::Reveal(5),
    price: 100,
};

pub static SHIELD_OF_FIRST_LIGHT: Spell = Spell {
    key: "shield_of_first_light",
    name: "Shield of First Light",
    level: 2,
    mana: Some(Mana::Dawn),
    learn: 40,
    cast: 20,
    effect: SpellEffect::Ward(25),
    price: 300,
};

pub static RADIANT_JUDGEMENT: Spell = Spell {
    key: "radiant_judgement",
    name: "Radiant Judgement",
    level: 2,
    mana: Some(Mana::Dawn),
    learn: 50,
    cast: 25,
    effect: SpellEffect::Strike(50),
    price: 400,
};

/// The Order of Dawn's spells, by level.
pub static BOOK: [&Spell; 5] = [
    &SUNLANCE,
    &HEALING_LIGHT,
    &MORNING_CLARITY,
    &SHIELD_OF_FIRST_LIGHT,
    &RADIANT_JUDGEMENT,
];

pub static HAWKS_EYE: Spell = Spell {
    key: "hawks_eye",
    name: "Hawk's Eye",
    level: 1,
    mana: None,
    learn: 0,
    cast: 10,
    effect: SpellEffect::Reveal(8),
    price: 200,
};

pub static GENTLE_RAIN: Spell = Spell {
    key: "gentle_rain",
    name: "Gentle Rain",
    level: 2,
    mana: None,
    learn: 0,
    cast: 20,
    effect: SpellEffect::Mend(70),
    price: 300,
};

pub static HAILSTORM: Spell = Spell {
    key: "hailstorm",
    name: "Hailstorm",
    level: 2,
    mana: None,
    learn: 0,
    cast: 20,
    effect: SpellEffect::Strike(35),
    price: 350,
};

/// The neutral spells, in no faction's book: only wizard's towers sell them.
pub static NEUTRAL: [&Spell; 3] = [&HAWKS_EYE, &GENTLE_RAIN, &HAILSTORM];

/// Every spell of the game: the book's, then the neutral ones.
pub fn every_spell() -> impl Iterator<Item = &'static Spell> {
    BOOK.into_iter().chain(NEUTRAL)
}

/// The spell saves and maps call `key`.
pub fn named(key: &str) -> Option<&'static Spell> {
    every_spell().find(|spell| spell.key == key)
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
    /// It is in another book, or neutral: only a wizard's tower sells it.
    Elsewhere,
}

/// Where a spell a wizard's tower sells stands for the faction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// It can be bought now.
    Ready,
    Known,
    /// The treasury holds less gold than the tower asks.
    TooDear,
}

/// What `effect` does to a squad: its leader's `health` (whole at `whole`), its `squad`'s
/// units and its `ward` (see [`Cast`]). On a miss nothing changes. Revealing touches no
/// squad: the caller lifts the fog.
pub fn befall(
    effect: SpellEffect,
    health: &mut u32,
    whole: u32,
    squad: &mut Squad,
    ward: &mut u32,
) -> Result<Cast, Miss> {
    match effect {
        SpellEffect::Strike(damage) => {
            // Never below 1: spells on the map weaken, they do not kill.
            let lost = damage.min(health.saturating_sub(1));
            *health -= lost;
            match lost + squad.wound(damage) {
                0 => Err(Miss::Unharmed),
                lost => Ok(Cast::Struck(lost)),
            }
        }
        SpellEffect::Mend(amount) => {
            let healed = amount.min(whole.saturating_sub(*health));
            *health += healed;
            match healed + squad.heal_all(amount) {
                0 => Err(Miss::Whole),
                healed => Ok(Cast::Mended(healed)),
            }
        }
        SpellEffect::Ward(percent) if *ward >= percent => Err(Miss::Warded),
        SpellEffect::Ward(percent) => {
            *ward = percent;
            Ok(Cast::Warded(percent))
        }
        SpellEffect::Reveal(_) => Ok(Cast::Revealed),
    }
}

/// Whether a spell can be cast now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Casting {
    Ready,
    /// The faction has not learned it.
    Unknown,
    /// It was cast this turn already.
    CastThisTurn,
    /// The treasury holds less of its mana than a cast costs.
    TooDear,
}

/// The spells the faction knows, whether one was learned this turn, and those cast this
/// turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spellbook {
    /// The faction's own mana: its book's spells are learned with it, and neutral ones
    /// cast with it.
    mana: Mana,
    known: Vec<&'static Spell>,
    learned_this_turn: bool,
    cast: Vec<&'static Spell>,
}

impl Spellbook {
    /// A faction's book, knowing nothing yet; `mana` is the faction's own.
    pub fn new(mana: Mana) -> Self {
        Self {
            mana,
            known: Vec::new(),
            learned_this_turn: false,
            cast: Vec::new(),
        }
    }

    /// The mana a cast of `spell` takes for this faction.
    pub fn mana_of(&self, spell: &Spell) -> Mana {
        spell.mana_for(self.mana)
    }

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
        } else if spell.mana != Some(self.mana) {
            Standing::Elsewhere
        } else if let Some(building) =
            buildings::opening_spells(spell.level).filter(|_| !buildings.opens_spells(spell.level))
        {
            Standing::Needs(building)
        } else if self.learned_this_turn {
            Standing::NextTurn
        } else if treasury.mana(self.mana) < spell.learn {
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
                let paid = treasury.spend_mana(self.mana, spell.learn);
                debug_assert!(paid);
                self.known.push(spell);
                self.learned_this_turn = true;
                Ok(())
            }
            other => Err(other),
        }
    }

    /// Whether `spell` can be cast now, with `treasury`.
    pub fn casting(&self, spell: &'static Spell, treasury: &Treasury) -> Casting {
        if !self.knows(spell) {
            Casting::Unknown
        } else if self.cast.contains(&spell) {
            Casting::CastThisTurn
        } else if treasury.mana(self.mana_of(spell)) < spell.cast {
            Casting::TooDear
        } else {
            Casting::Ready
        }
    }

    /// Pays a cast of `spell` from `treasury` and marks it cast this turn, if it is
    /// [`Casting::Ready`]; otherwise says why not and changes nothing.
    pub fn pay_cast(
        &mut self,
        spell: &'static Spell,
        treasury: &mut Treasury,
    ) -> Result<(), Casting> {
        match self.casting(spell, treasury) {
            Casting::Ready => {
                // Ready means the treasury holds enough.
                let paid = treasury.spend_mana(self.mana_of(spell), spell.cast);
                debug_assert!(paid);
                self.cast.push(spell);
                Ok(())
            }
            other => Err(other),
        }
    }

    /// Where `spell`, sold at a wizard's tower, stands with the treasury's `gold`.
    pub fn offer(&self, spell: &'static Spell, gold: u32) -> Offer {
        if self.knows(spell) {
            Offer::Known
        } else if gold < spell.price {
            Offer::TooDear
        } else {
            Offer::Ready
        }
    }

    /// Buys `spell` at a wizard's tower for its price in gold from `treasury`, if it is
    /// [`Offer::Ready`]: known at once, whatever its level and the spells learned this
    /// turn. Otherwise says why not and changes nothing.
    pub fn buy(&mut self, spell: &'static Spell, treasury: &mut Treasury) -> Result<(), Offer> {
        match self.offer(spell, treasury.gold) {
            Offer::Ready => {
                treasury.gold -= spell.price;
                self.known.push(spell);
                Ok(())
            }
            other => Err(other),
        }
    }

    /// The faction begins a turn: a spell may be learned again, and each known one cast.
    pub fn new_turn(&mut self) {
        self.learned_this_turn = false;
        self.cast.clear();
    }

    /// The keys of the spells known, as a save keeps them.
    pub fn keys(&self) -> Vec<String> {
        self.known
            .iter()
            .map(|spell| spell.key.to_owned())
            .collect()
    }

    /// The keys of the spells cast this turn, as a save keeps them.
    pub fn cast_keys(&self) -> Vec<String> {
        self.cast.iter().map(|spell| spell.key.to_owned()).collect()
    }

    /// The book of the faction whose mana is `mana`, as a save names its spells: those
    /// `known`, and those `cast` this turn (only known ones). A name this game does not
    /// know is reported and left out, and so is one named twice.
    pub fn saved(mana: Mana, known: &[String], learned_this_turn: bool, cast: &[String]) -> Self {
        let mut book = Self {
            learned_this_turn,
            ..Self::new(mana)
        };
        for key in known {
            match named(key) {
                Some(spell) if !book.knows(spell) => book.known.push(spell),
                Some(_) => {}
                None => tracing::warn!(spell = %key, "a save names an unknown spell"),
            }
        }
        for key in cast {
            match named(key) {
                Some(spell) if book.knows(spell) && !book.cast.contains(&spell) => {
                    book.cast.push(spell);
                }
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
        let mut book = Spellbook::new(Mana::Dawn);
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
        let mut book = Spellbook::new(Mana::Dawn);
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
        let mut book = Spellbook::new(Mana::Dawn);
        book.learn(&MORNING_CLARITY, &Buildings::default(), &mut dawn(100))
            .unwrap();
        let keys = book.keys();
        assert_eq!(keys, ["morning_clarity"]);
        assert_eq!(Spellbook::saved(Mana::Dawn, &keys, true, &[]), book);
        let odd = [
            "fireball".to_owned(),
            "morning_clarity".into(),
            "morning_clarity".into(),
        ];
        let read = Spellbook::saved(Mana::Dawn, &odd, false, &[]);
        assert_eq!(
            read.keys(),
            ["morning_clarity"],
            "unknown and doubled names left out"
        );
        assert!(!read.learned_this_turn());
    }

    #[test]
    fn a_known_spell_is_cast_once_a_turn_for_its_mana() {
        let mut book = Spellbook::new(Mana::Dawn);
        let buildings = Buildings::default();
        let mut treasury = dawn(SUNLANCE.learn + 2 * SUNLANCE.cast);
        assert_eq!(book.casting(&SUNLANCE, &treasury), Casting::Unknown);
        assert_eq!(
            book.pay_cast(&SUNLANCE, &mut treasury),
            Err(Casting::Unknown)
        );
        book.learn(&SUNLANCE, &buildings, &mut treasury).unwrap();
        assert_eq!(book.casting(&SUNLANCE, &treasury), Casting::Ready);
        assert_eq!(book.pay_cast(&SUNLANCE, &mut treasury), Ok(()));
        assert_eq!(treasury.mana(Mana::Dawn), SUNLANCE.cast);
        assert_eq!(
            book.pay_cast(&SUNLANCE, &mut treasury),
            Err(Casting::CastThisTurn)
        );
        assert_eq!(treasury.mana(Mana::Dawn), SUNLANCE.cast, "nothing paid");
        book.new_turn();
        let mut poor = dawn(SUNLANCE.cast - 1);
        assert_eq!(book.pay_cast(&SUNLANCE, &mut poor), Err(Casting::TooDear));
        assert_eq!(book.pay_cast(&SUNLANCE, &mut treasury), Ok(()));
        assert_eq!(treasury.mana(Mana::Dawn), 0);
    }

    #[test]
    fn a_spell_is_aimed_at_a_seen_tile_with_the_squad_it_takes() {
        let strike = SUNLANCE.effect;
        let mend = HEALING_LIGHT.effect;
        let ward = SHIELD_OF_FIRST_LIGHT.effect;
        let reveal = MORNING_CLARITY.effect;
        for effect in [strike, mend, ward, reveal] {
            assert_eq!(aim_at(effect, false, Some(false)), Err(Miss::Hidden));
        }
        assert_eq!(aim_at(strike, true, Some(false)), Ok(()));
        assert_eq!(aim_at(strike, true, Some(true)), Err(Miss::NoFoe));
        assert_eq!(aim_at(strike, true, None), Err(Miss::NoFoe));
        for own in [mend, ward] {
            assert_eq!(aim_at(own, true, Some(true)), Ok(()));
            assert_eq!(aim_at(own, true, Some(false)), Err(Miss::NoOwn));
            assert_eq!(aim_at(own, true, None), Err(Miss::NoOwn));
        }
        for standing in [None, Some(true), Some(false)] {
            assert_eq!(aim_at(reveal, true, standing), Ok(()));
        }
        for aim in [Aim::Foe, Aim::Own, Aim::Land] {
            assert!(crate::game::locale::is_translated(aim.prompt()), "{aim:?}");
        }
        for miss in [
            Miss::Hidden,
            Miss::NoFoe,
            Miss::NoOwn,
            Miss::Unharmed,
            Miss::Whole,
            Miss::Warded,
            Miss::Clear,
        ] {
            assert!(crate::game::locale::is_translated(miss.text()), "{miss:?}");
        }
    }

    #[test]
    fn spells_weaken_mend_and_ward_a_squad_but_never_kill() {
        use crate::game::world::figure::{AEGIS_KNIGHT, PALADIN};
        use crate::game::world::squad::Cell;
        let mut squad = Squad::new(&PALADIN, Cell::FRONT_MIDDLE);
        squad
            .add(&AEGIS_KNIGHT, 30, Cell::parse("front top").unwrap())
            .unwrap();
        let unit_whole = squad.units()[0].max_health();
        let (mut health, whole, mut ward) = (20, 100, 0);
        let strike = SpellEffect::Strike(25);
        // The leader keeps 1 (19 lost), the unit loses 25.
        assert_eq!(
            befall(strike, &mut health, whole, &mut squad, &mut ward),
            Ok(Cast::Struck(19 + 25))
        );
        assert_eq!((health, squad.units()[0].health), (1, 5));
        assert_eq!(
            befall(strike, &mut health, whole, &mut squad, &mut ward),
            Ok(Cast::Struck(4))
        );
        assert_eq!(
            befall(strike, &mut health, whole, &mut squad, &mut ward),
            Err(Miss::Unharmed),
            "everyone is down to 1"
        );
        assert_eq!((health, squad.units()[0].health), (1, 1));

        let mend = SpellEffect::Mend(1000);
        assert_eq!(
            befall(mend, &mut health, whole, &mut squad, &mut ward),
            Ok(Cast::Mended(whole - 1 + unit_whole - 1))
        );
        assert_eq!((health, squad.units()[0].health), (whole, unit_whole));
        assert_eq!(
            befall(mend, &mut health, whole, &mut squad, &mut ward),
            Err(Miss::Whole)
        );

        let shield = SpellEffect::Ward(25);
        assert_eq!(
            befall(shield, &mut health, whole, &mut squad, &mut ward),
            Ok(Cast::Warded(25))
        );
        assert_eq!(ward, 25);
        assert_eq!(
            befall(shield, &mut health, whole, &mut squad, &mut ward),
            Err(Miss::Warded)
        );
        assert_eq!(
            befall(
                SpellEffect::Ward(10),
                &mut health,
                whole,
                &mut squad,
                &mut ward
            ),
            Err(Miss::Warded),
            "a weaker ward does not replace a stronger one"
        );
        assert_eq!(ward, 25);
    }

    #[test]
    fn saves_keep_the_spells_cast_this_turn() {
        let mut book = Spellbook::new(Mana::Dawn);
        let mut treasury = dawn(100);
        book.learn(&SUNLANCE, &Buildings::default(), &mut treasury)
            .unwrap();
        book.pay_cast(&SUNLANCE, &mut treasury).unwrap();
        let read = Spellbook::saved(Mana::Dawn, &book.keys(), true, &book.cast_keys());
        assert_eq!(read, book);
        assert_eq!(read.casting(&SUNLANCE, &treasury), Casting::CastThisTurn);
        // A spell cast but not known is left out.
        let odd = Spellbook::saved(Mana::Dawn, &[], false, &["sunlance".to_owned()]);
        assert!(odd.cast_keys().is_empty());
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
            assert_eq!(spell.mana, Some(Mana::Dawn), "{}", spell.key);
            assert!(spell.price > 0, "{}", spell.key);
            assert!(
                spell.level == 1 || buildings::opening_spells(spell.level).is_some(),
                "a building opens {}",
                spell.key
            );
        }
        assert_eq!(level, TOP_LEVEL, "the book reaches the top level");
        for spell in NEUTRAL {
            assert_eq!(named(spell.key), Some(spell));
            assert!(
                crate::game::locale::is_translated(spell.name),
                "{}",
                spell.key
            );
            assert!((1..=TOP_LEVEL).contains(&spell.level), "{}", spell.key);
            assert_eq!((spell.mana, spell.learn), (None, 0), "{}", spell.key);
            assert!(spell.cast > 0 && spell.price > 0, "{}", spell.key);
            assert!(BOOK.iter().all(|other| other.key != spell.key));
        }
    }

    #[test]
    fn a_tower_sells_any_level_for_gold_at_any_time() {
        let mut book = Spellbook::new(Mana::Dawn);
        let mut treasury = Treasury::of_gold(RADIANT_JUDGEMENT.price + HAILSTORM.price - 1);
        treasury.add(dawn(30));
        // The second level without the Mage Tower, and after a spell learned this turn.
        book.learned_this_turn = true;
        assert_eq!(book.buy(&RADIANT_JUDGEMENT, &mut treasury), Ok(()));
        assert!(book.knows(&RADIANT_JUDGEMENT));
        assert_eq!(treasury.gold, HAILSTORM.price - 1);
        assert_eq!(treasury.mana(Mana::Dawn), 30, "a tower takes no mana");
        assert_eq!(
            book.buy(&RADIANT_JUDGEMENT, &mut treasury),
            Err(Offer::Known)
        );
        assert_eq!(book.buy(&HAILSTORM, &mut treasury), Err(Offer::TooDear));
        assert_eq!(treasury.gold, HAILSTORM.price - 1, "nothing paid");
        treasury.gold += 1;
        assert_eq!(book.offer(&HAILSTORM, treasury.gold), Offer::Ready);
        assert_eq!(book.buy(&HAILSTORM, &mut treasury), Ok(()));
        assert!(
            book.learned_this_turn(),
            "the book's own limit is untouched"
        );
        // The book cannot teach a neutral spell; it is cast with the faction's mana.
        assert_eq!(
            book.standing(&GENTLE_RAIN, &Buildings::default(), &treasury),
            Standing::Elsewhere
        );
        assert_eq!(book.mana_of(&HAILSTORM), Mana::Dawn);
        assert_eq!(book.casting(&HAILSTORM, &treasury), Casting::Ready);
        assert_eq!(book.pay_cast(&HAILSTORM, &mut treasury), Ok(()));
        assert_eq!(treasury.mana(Mana::Dawn), 30 - HAILSTORM.cast);
        // Saves keep it by name.
        let read = Spellbook::saved(Mana::Dawn, &book.keys(), true, &book.cast_keys());
        assert_eq!(read, book);
    }
}
