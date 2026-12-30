//! A side's treasury and its income: gold, and mana of one kind per faction (see
//! docs/design.md "Resources"). Gold pays for hiring and buildings, mana for spells
//! (both still to come); battles bring gold, and a capital brings gold and its
//! faction's mana as each of its side's turns begins, as do the gold mines and mana
//! sources ([`Site`]) and the cities ([`City`]) the side holds.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::squad::Garrison;

/// A kind of mana: one per faction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mana {
    /// The Order of Dawn's.
    Dawn,
    /// The Ash Forge's.
    Ash,
}

/// How many kinds of mana there are.
pub const MANA_KINDS: usize = 2;

/// *Default:* what a capital brings as each of its side's turns begins: gold, and mana
/// of its faction's kind.
pub const CAPITAL_GOLD: u32 = 100;
pub const CAPITAL_MANA: u32 = 10;
/// *Default:* what a gold mine and a mana source bring their holder each turn.
pub const MINE_GOLD: u32 = 50;
pub const SOURCE_MANA: u32 = 10;
/// *Defaults* for cities (docs/design.md "Cities"): the highest level; per level, the
/// gold a city brings each turn, the share of their health its fighters regain each
/// turn (percent) and the armor its defenders gain in battle; and the gold the next
/// level costs, per level the city has.
pub const CITY_LEVELS: u32 = 5;
pub const CITY_GOLD: u32 = 25;
pub const CITY_HEAL: u32 = 10;
pub const CITY_GUARD: u32 = 5;
pub const CITY_PRICE: u32 = 200;
/// *Default:* the capital heals as a city of the highest level.
pub const CAPITAL_HEAL: u32 = CITY_HEAL * CITY_LEVELS;
/// *Default:* the capital lends its garrison armor as a city of the highest level.
pub const CAPITAL_GUARD: u32 = CITY_GUARD * CITY_LEVELS;

impl Mana {
    pub const ALL: [Mana; MANA_KINDS] = [Mana::Dawn, Mana::Ash];

    /// The English name, a key into the interface languages.
    pub fn name(self) -> &'static str {
        match self {
            Mana::Dawn => "Dawn mana",
            Mana::Ash => "Ash mana",
        }
    }

    /// Its name in saves.
    pub fn key(self) -> &'static str {
        match self {
            Mana::Dawn => "dawn",
            Mana::Ash => "ash",
        }
    }

    pub fn named(key: &str) -> Option<Mana> {
        Mana::ALL.into_iter().find(|kind| kind.key() == key)
    }

    fn slot(self) -> usize {
        self as usize
    }
}

/// Gold and each kind of mana: a side's treasury, or what comes into it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Treasury {
    pub gold: u32,
    mana: [u32; MANA_KINDS],
}

impl Treasury {
    /// `amount` gold.
    pub fn of_gold(amount: u32) -> Self {
        Self {
            gold: amount,
            ..Self::default()
        }
    }

    /// `amount` mana of `kind`.
    pub fn of_mana(kind: Mana, amount: u32) -> Self {
        let mut treasury = Self::default();
        treasury.mana[kind.slot()] = amount;
        treasury
    }

    /// What a capital of the faction with mana `kind` brings each turn.
    pub fn capital_income(kind: Mana) -> Self {
        let mut income = Self::of_gold(CAPITAL_GOLD);
        income.add(Self::of_mana(kind, CAPITAL_MANA));
        income
    }

    pub fn mana(&self, kind: Mana) -> u32 {
        self.mana[kind.slot()]
    }

    /// Takes `amount` mana of `kind` out, if there is that much; otherwise changes
    /// nothing and says so.
    pub fn spend_mana(&mut self, kind: Mana, amount: u32) -> bool {
        let have = &mut self.mana[kind.slot()];
        match have.checked_sub(amount) {
            Some(left) => {
                *have = left;
                true
            }
            None => false,
        }
    }

    /// Adds `income` (each amount at most `u32::MAX`).
    pub fn add(&mut self, income: Treasury) {
        self.gold = self.gold.saturating_add(income.gold);
        for (have, more) in self.mana.iter_mut().zip(income.mana) {
            *have = have.saturating_add(more);
        }
    }

    /// The mana as a save keeps it: each kind's key and amount, kinds with none left
    /// out.
    pub fn saved_mana(&self) -> BTreeMap<String, u32> {
        Mana::ALL
            .into_iter()
            .filter(|&kind| self.mana(kind) > 0)
            .map(|kind| (kind.key().to_owned(), self.mana(kind)))
            .collect()
    }

    /// A save's treasury: its gold and mana (a kind this game does not know is reported
    /// and left out).
    pub fn saved(gold: u32, mana: &BTreeMap<String, u32>) -> Self {
        let mut treasury = Self {
            gold,
            ..Self::default()
        };
        for (key, &amount) in mana {
            match Mana::named(key) {
                Some(kind) => treasury.mana[kind.slot()] = amount,
                None => tracing::warn!(kind = %key, "a save names an unknown mana"),
            }
        }
        treasury
    }
}

/// What stands on a site of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteKind {
    GoldMine,
    ManaSource(Mana),
}

impl SiteKind {
    pub const ALL: [SiteKind; 1 + MANA_KINDS] = [
        SiteKind::GoldMine,
        SiteKind::ManaSource(Mana::Dawn),
        SiteKind::ManaSource(Mana::Ash),
    ];

    /// The English name, a key into the interface languages.
    pub fn name(self) -> &'static str {
        match self {
            SiteKind::GoldMine => "Gold mine",
            SiteKind::ManaSource(Mana::Dawn) => "Dawn mana source",
            SiteKind::ManaSource(Mana::Ash) => "Ash mana source",
        }
    }

    /// Its name in map files: `gold_mine`, `dawn_source`, `ash_source`.
    pub fn key(self) -> String {
        match self {
            SiteKind::GoldMine => "gold_mine".to_owned(),
            SiteKind::ManaSource(kind) => format!("{}_source", kind.key()),
        }
    }

    pub fn named(key: &str) -> Option<SiteKind> {
        SiteKind::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// What it brings its holder each turn.
    pub fn income(self) -> Treasury {
        match self {
            SiteKind::GoldMine => Treasury::of_gold(MINE_GOLD),
            SiteKind::ManaSource(kind) => Treasury::of_mana(kind, SOURCE_MANA),
        }
    }
}

/// A gold mine or a mana source on its tile, and the side that holds it (an index into
/// the turn order; nobody's at first). A side takes it by stepping on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub kind: SiteKind,
    pub tile: (usize, usize),
    pub holder: Option<usize>,
}

impl Site {
    /// `side` takes the site; whether it was someone else's (or nobody's) until now.
    pub fn take(&mut self, side: usize) -> bool {
        let taken = self.holder != Some(side);
        self.holder = Some(side);
        taken
    }
}

/// What the sites `side` holds bring it each turn.
pub fn income_of_sites(sites: &[Site], side: usize) -> Treasury {
    let mut income = Treasury::default();
    for site in sites.iter().filter(|site| site.holder == Some(side)) {
        income.add(site.kind.income());
    }
    income
}

/// A city on its tile: its level (1 to [`CITY_LEVELS`]), the side that holds it (an
/// index into the turn order; nobody's at first) and the fighters that guard it. A side
/// takes it by beating its garrison, or by walking in while nobody guards it.
#[derive(Debug, Clone)]
pub struct City {
    pub tile: (usize, usize),
    level: u32,
    pub holder: Option<usize>,
    pub garrison: Garrison,
}

impl City {
    /// A city of `level` (kept within 1 to [`CITY_LEVELS`]), its garrison as many
    /// places as the level opens, empty.
    pub fn new(tile: (usize, usize), level: u32, holder: Option<usize>) -> Self {
        let level = level.clamp(1, CITY_LEVELS);
        Self {
            tile,
            level,
            holder,
            garrison: Garrison::with_places(places_of(level)),
        }
    }

    pub fn level(&self) -> u32 {
        self.level
    }

    /// The gold it brings its holder each turn.
    pub fn income(&self) -> Treasury {
        Treasury::of_gold(CITY_GOLD * self.level)
    }

    /// The share of their whole health (percent) that its garrison, and a squad of its
    /// holder's standing in it, regain as each of the holder's turns begins.
    pub fn heal(&self) -> u32 {
        CITY_HEAL * self.level
    }

    /// The armor its defenders gain in a battle for it.
    pub fn guard(&self) -> u32 {
        CITY_GUARD * self.level
    }

    /// The gold the next level costs; `None` at the highest.
    pub fn price(&self) -> Option<u32> {
        (self.level < CITY_LEVELS).then_some(CITY_PRICE * self.level)
    }

    /// Raises the city a level, paid from `treasury`; whether it could (not at the
    /// highest level, the gold there). The garrison gains a place.
    pub fn grow(&mut self, treasury: &mut Treasury) -> bool {
        let Some(price) = self.price().filter(|&price| treasury.gold >= price) else {
            return false;
        };
        treasury.gold -= price;
        self.level += 1;
        self.garrison.set_places(places_of(self.level));
        true
    }

    /// Nobody of its holder's guards it.
    pub fn unguarded(&self) -> bool {
        self.garrison.units().is_empty()
    }

    /// `side` takes the city; whether it was someone else's (or nobody's) until now.
    pub fn take(&mut self, side: usize) -> bool {
        let taken = self.holder != Some(side);
        self.holder = Some(side);
        taken
    }
}

/// The places a city's garrison has at `level`: 2 at the first, one more each level.
pub fn places_of(level: u32) -> u32 {
    level + 1
}

/// What the cities `side` holds bring it each turn.
pub fn income_of_cities(cities: &[City], side: usize) -> Treasury {
    let mut income = Treasury::default();
    for city in cities.iter().filter(|city| city.holder == Some(side)) {
        income.add(city.income());
    }
    income
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::figure::AEGIS_KNIGHT;
    use crate::game::world::squad::Cell;

    #[test]
    fn cities_grow_for_gold_and_give_more_as_they_do() {
        let mut city = City::new((3, 4), 0, None);
        assert_eq!(city.level(), 1, "the level starts at 1");
        assert!(city.unguarded());
        assert_eq!(city.garrison.places(), 2);
        assert_eq!(city.income().gold, CITY_GOLD);
        assert_eq!((city.heal(), city.guard()), (CITY_HEAL, CITY_GUARD));
        // Nothing comes from a city nobody holds; its holder's income grows with it.
        let mut cities = vec![city.clone()];
        assert_eq!(income_of_cities(&cities, 0), Treasury::default());
        cities[0].take(0);
        assert_eq!(income_of_cities(&cities, 0).gold, CITY_GOLD);
        assert_eq!(income_of_cities(&cities, 1), Treasury::default());
        // Growing costs its price, and opens a place.
        let mut treasury = Treasury::of_gold(CITY_PRICE - 1);
        assert!(!city.grow(&mut treasury), "not enough gold");
        assert_eq!(city.level(), 1);
        treasury.gold = CITY_PRICE + 5;
        assert!(city.grow(&mut treasury));
        assert_eq!((city.level(), treasury.gold), (2, 5));
        assert_eq!(city.garrison.places(), 3);
        assert_eq!(city.income().gold, 2 * CITY_GOLD);
        assert_eq!(city.price(), Some(2 * CITY_PRICE));
        // Up to the highest level, no further.
        treasury.gold = 100_000;
        while city.grow(&mut treasury) {}
        assert_eq!(city.level(), CITY_LEVELS);
        assert_eq!(city.price(), None);
        assert_eq!(city.garrison.places(), CITY_LEVELS + 1);
        assert_eq!(
            treasury.gold,
            100_000 - CITY_PRICE * (2 + 3 + 4),
            "levels 3, 4 and 5 paid"
        );
        // A guarded city; taking it changes hands once.
        let mut city = City::new((0, 0), 9, Some(1));
        assert_eq!(city.level(), CITY_LEVELS);
        city.garrison
            .add_ranked(
                &AEGIS_KNIGHT,
                crate::game::world::experience::Rank::FIRST,
                1,
                Cell::FRONT_MIDDLE,
            )
            .unwrap();
        assert!(!city.unguarded());
        assert!(city.take(0));
        assert!(!city.take(0));
    }

    #[test]
    fn held_sites_bring_their_holder_gold_and_mana() {
        let site = |kind, x| Site {
            kind,
            tile: (x, 0),
            holder: None,
        };
        let mut sites = [
            site(SiteKind::GoldMine, 0),
            site(SiteKind::GoldMine, 1),
            site(SiteKind::ManaSource(Mana::Ash), 2),
        ];
        assert_eq!(income_of_sites(&sites, 0), Treasury::default());
        assert!(sites[0].take(0));
        assert!(!sites[0].take(0), "already its own");
        assert!(sites[2].take(0));
        assert!(sites[1].take(1));
        let income = income_of_sites(&sites, 0);
        assert_eq!(income.gold, MINE_GOLD);
        assert_eq!(income.mana(Mana::Ash), SOURCE_MANA);
        assert_eq!(income.mana(Mana::Dawn), 0);
        // Taken back by the other side.
        assert!(sites[2].take(1));
        assert_eq!(income_of_sites(&sites, 0), Treasury::of_gold(MINE_GOLD));
    }

    #[test]
    fn site_kinds_are_named_in_map_files_and_translated() {
        for kind in SiteKind::ALL {
            assert_eq!(SiteKind::named(&kind.key()), Some(kind));
            assert!(crate::game::locale::is_translated(kind.name()));
        }
        assert_eq!(
            SiteKind::named("dawn_source"),
            Some(SiteKind::ManaSource(Mana::Dawn))
        );
        assert_eq!(SiteKind::named("silver_mine"), None);
    }

    #[test]
    fn a_capital_brings_gold_and_its_factions_mana() {
        let mut treasury = Treasury::default();
        treasury.add(Treasury::capital_income(Mana::Dawn));
        treasury.add(Treasury::capital_income(Mana::Dawn));
        assert_eq!(treasury.gold, 2 * CAPITAL_GOLD);
        assert_eq!(treasury.mana(Mana::Dawn), 2 * CAPITAL_MANA);
        assert_eq!(treasury.mana(Mana::Ash), 0);
        // No overflow.
        treasury.gold = u32::MAX - 1;
        treasury.add(Treasury::capital_income(Mana::Ash));
        assert_eq!(treasury.gold, u32::MAX);
        assert_eq!(treasury.mana(Mana::Ash), CAPITAL_MANA);
    }

    #[test]
    fn mana_is_saved_by_name_and_read_back() {
        let mut treasury = Treasury {
            gold: 240,
            ..Treasury::default()
        };
        treasury.add(Treasury::capital_income(Mana::Ash));
        treasury.gold = 240;
        let saved = treasury.saved_mana();
        assert_eq!(saved.len(), 1, "kinds with none are left out");
        assert_eq!(saved.get("ash"), Some(&CAPITAL_MANA));
        let mut with_unknown = saved.clone();
        with_unknown.insert("starlight".into(), 5);
        assert_eq!(Treasury::saved(240, &with_unknown), treasury);
        for kind in Mana::ALL {
            assert_eq!(Mana::named(kind.key()), Some(kind));
            assert!(crate::game::locale::is_translated(kind.name()));
        }
    }
}
