//! The capital's buildings (docs/design.md "Capital buildings"): bought with gold from
//! the treasury, at most one a turn, each standing at once. A building opens a branch of
//! the faction's fighters: until it stands, a fighter of the kind it opens waits with a
//! full experience bar instead of growing into the next kind (see
//! [`super::experience::gain`]). Or it opens a level of spells to learn (see
//! [`super::spells`]). A building may need another to stand first, which makes the
//! buildings a tree; with step 6.5 they also decide what the capital hires.
//!
//! The buildings, their prices and names are starting values (*defaults*).

use super::economy::Treasury;
use super::figure::{AEGIS_KNIGHT, FigureKind};

/// What a building opens once it stands.
#[derive(Debug, Clone, Copy)]
pub enum Opens {
    /// Fighters of this kind grow into its [`FigureKind::upgrade`].
    Branch(&'static FigureKind),
    /// Spells of this level may be learned.
    Spells(u32),
}

/// One of the capital's buildings.
#[derive(Debug)]
pub struct Building {
    /// Its name in saves.
    pub key: &'static str,
    /// The English name, a key into the interface languages.
    pub name: &'static str,
    /// The gold it costs.
    pub price: u32,
    /// The building that has to stand first, if any.
    pub needs: Option<&'static Building>,
    pub opens: Opens,
}

impl Building {
    /// The kind whose branch it opens, if it opens one.
    pub fn branch(&self) -> Option<&'static FigureKind> {
        match self.opens {
            Opens::Branch(kind) => Some(kind),
            Opens::Spells(_) => None,
        }
    }

    /// The level of spells it opens, if it opens one.
    pub fn spell_level(&self) -> Option<u32> {
        match self.opens {
            Opens::Spells(level) => Some(level),
            Opens::Branch(_) => None,
        }
    }
}

// Buildings are told apart by their key, the name saves keep.
impl PartialEq for Building {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Building {}

/// *Default:* opens the Aegis Knight's branch, into the Gilded Aegis.
pub static GILDED_HALL: Building = Building {
    key: "gilded_hall",
    name: "Gilded Hall",
    price: 400,
    needs: None,
    opens: Opens::Branch(&AEGIS_KNIGHT),
};

/// *Default:* opens the spells of the second level (docs/design.md "Spells").
pub static MAGE_TOWER: Building = Building {
    key: "mage_tower",
    name: "Mage Tower",
    price: 300,
    needs: None,
    opens: Opens::Spells(2),
};

/// The Order of Dawn's buildings, each after the one it needs. The faction has one
/// branch so far (docs/design.md "Experience") and two levels of spells; the tree grows
/// with new kinds.
pub static TREE: [&Building; 2] = [&GILDED_HALL, &MAGE_TOWER];

/// The building of [`TREE`] saves call `key`.
pub fn named(key: &str) -> Option<&'static Building> {
    TREE.into_iter().find(|building| building.key == key)
}

/// The building of [`TREE`] that opens the branch of `kind`, if one does.
pub fn opening(kind: &FigureKind) -> Option<&'static Building> {
    TREE.into_iter().find(|building| {
        building
            .branch()
            .is_some_and(|opened| std::ptr::eq(opened, kind))
    })
}

/// The building of [`TREE`] that opens the spells of `level`, if one does (none for
/// the first level: those are open from the start).
pub fn opening_spells(level: u32) -> Option<&'static Building> {
    TREE.into_iter()
        .find(|building| building.spell_level() == Some(level))
}

/// How far down the tree `building` stands: 0 for one that needs nothing.
pub fn depth(building: &Building) -> usize {
    let mut depth = 0;
    let mut parent = building.needs;
    while let Some(next) = parent {
        depth += 1;
        parent = next.needs;
    }
    depth
}

/// Where a building stands for the capital, as its screen tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Built,
    /// It can go up now.
    Ready,
    /// This one has to stand first.
    Needs(&'static Building),
    /// A building went up this turn already.
    NextTurn,
    /// The treasury holds less gold than it costs.
    TooDear,
}

/// The capital's buildings that stand, and whether one went up this turn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Buildings {
    built: Vec<&'static Building>,
    built_this_turn: bool,
}

impl Buildings {
    pub fn has(&self, building: &'static Building) -> bool {
        self.built.contains(&building)
    }

    /// Whether a building went up this turn.
    pub fn built_this_turn(&self) -> bool {
        self.built_this_turn
    }

    /// Whether the branch of `kind` is open: the building that opens it stands, or no
    /// building of the tree opens it (nothing to wait for).
    pub fn opens(&self, kind: &FigureKind) -> bool {
        opening(kind).is_none_or(|building| self.has(building))
    }

    /// Whether spells of `level` may be learned: the building that opens them stands, or
    /// no building of the tree opens them.
    pub fn opens_spells(&self, level: u32) -> bool {
        opening_spells(level).is_none_or(|building| self.has(building))
    }

    /// Where `building` stands with `gold` in the treasury.
    pub fn standing(&self, building: &'static Building, gold: u32) -> Standing {
        if self.has(building) {
            Standing::Built
        } else if let Some(parent) = building.needs.filter(|parent| !self.has(parent)) {
            Standing::Needs(parent)
        } else if self.built_this_turn {
            Standing::NextTurn
        } else if gold < building.price {
            Standing::TooDear
        } else {
            Standing::Ready
        }
    }

    /// Puts `building` up, paid from `treasury`, if it is [`Standing::Ready`];
    /// otherwise says why not and changes nothing.
    pub fn build(
        &mut self,
        building: &'static Building,
        treasury: &mut Treasury,
    ) -> Result<(), Standing> {
        match self.standing(building, treasury.gold) {
            Standing::Ready => {
                treasury.gold -= building.price;
                self.built.push(building);
                self.built_this_turn = true;
                Ok(())
            }
            other => Err(other),
        }
    }

    /// The capital's side begins a turn: a building may go up again.
    pub fn new_turn(&mut self) {
        self.built_this_turn = false;
    }

    /// The keys of the buildings that stand, as a save keeps them.
    pub fn keys(&self) -> Vec<String> {
        self.built
            .iter()
            .map(|building| building.key.to_owned())
            .collect()
    }

    /// The buildings a save names (a name this game does not know is reported and left
    /// out, and so is one named twice).
    pub fn saved(keys: &[String], built_this_turn: bool) -> Self {
        let mut buildings = Self {
            built: Vec::new(),
            built_this_turn,
        };
        for key in keys {
            match named(key) {
                Some(building) if !buildings.has(building) => buildings.built.push(building),
                Some(_) => {}
                None => tracing::warn!(building = %key, "a save names an unknown building"),
            }
        }
        buildings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::figure::{GILDED_AEGIS, KNIGHT};

    /// A branch below the Gilded Hall, for the tree's rules (the game has none yet).
    static GILDED_SPIRE: Building = Building {
        key: "gilded_spire",
        name: "Gilded Spire",
        price: 300,
        needs: Some(&GILDED_HALL),
        opens: Opens::Branch(&GILDED_AEGIS),
    };

    #[test]
    fn a_building_costs_its_gold_and_one_goes_up_a_turn() {
        let mut buildings = Buildings::default();
        let mut treasury = Treasury::of_gold(GILDED_HALL.price - 1);
        assert_eq!(
            buildings.standing(&GILDED_HALL, treasury.gold),
            Standing::TooDear
        );
        assert_eq!(
            buildings.build(&GILDED_HALL, &mut treasury),
            Err(Standing::TooDear)
        );
        assert_eq!(treasury.gold, GILDED_HALL.price - 1, "nothing paid");
        treasury.gold = GILDED_HALL.price + 350;
        assert_eq!(
            buildings.standing(&GILDED_HALL, treasury.gold),
            Standing::Ready
        );
        assert_eq!(buildings.build(&GILDED_HALL, &mut treasury), Ok(()));
        assert_eq!(treasury.gold, 350);
        assert!(buildings.has(&GILDED_HALL) && buildings.built_this_turn());
        assert_eq!(
            buildings.build(&GILDED_HALL, &mut treasury),
            Err(Standing::Built),
            "it stands already"
        );
        // The next one waits for the next turn, even with the gold there.
        assert_eq!(
            buildings.build(&GILDED_SPIRE, &mut treasury),
            Err(Standing::NextTurn)
        );
        buildings.new_turn();
        assert_eq!(buildings.build(&GILDED_SPIRE, &mut treasury), Ok(()));
        assert_eq!(treasury.gold, 50);
    }

    #[test]
    fn a_building_needs_its_parent_first() {
        let mut buildings = Buildings::default();
        let mut treasury = Treasury::of_gold(10_000);
        assert_eq!(depth(&GILDED_HALL), 0);
        assert_eq!(depth(&GILDED_SPIRE), 1);
        assert_eq!(
            buildings.build(&GILDED_SPIRE, &mut treasury),
            Err(Standing::Needs(&GILDED_HALL))
        );
        assert_eq!(treasury.gold, 10_000);
        // A missing parent tells before a building that went up this turn.
        buildings.build(&GILDED_HALL, &mut treasury).unwrap();
        buildings.new_turn();
        buildings.built_this_turn = true;
        assert_eq!(
            buildings.standing(&GILDED_SPIRE, treasury.gold),
            Standing::NextTurn
        );
        assert_eq!(
            Buildings::default().standing(&GILDED_SPIRE, 0),
            Standing::Needs(&GILDED_HALL)
        );
    }

    #[test]
    fn a_building_opens_its_branch() {
        let mut buildings = Buildings::default();
        assert!(!buildings.opens(&AEGIS_KNIGHT));
        assert!(
            buildings.opens(&KNIGHT),
            "no building opens it: nothing to wait for"
        );
        buildings
            .build(&GILDED_HALL, &mut Treasury::of_gold(GILDED_HALL.price))
            .unwrap();
        assert!(buildings.opens(&AEGIS_KNIGHT));
        assert_eq!(opening(&AEGIS_KNIGHT), Some(&GILDED_HALL));
        assert_eq!(opening(&GILDED_AEGIS), None);
    }

    #[test]
    fn the_mage_tower_opens_the_second_level_of_spells() {
        let mut buildings = Buildings::default();
        assert!(
            buildings.opens_spells(1),
            "the first level is open from the start"
        );
        assert!(!buildings.opens_spells(2));
        assert_eq!(opening_spells(2), Some(&MAGE_TOWER));
        assert_eq!(opening_spells(1), None);
        buildings
            .build(&MAGE_TOWER, &mut Treasury::of_gold(MAGE_TOWER.price))
            .unwrap();
        assert!(buildings.opens_spells(2));
        assert!(
            !buildings.opens(&AEGIS_KNIGHT),
            "the tower opens no branch of fighters"
        );
    }

    #[test]
    fn saves_keep_the_buildings_by_name() {
        let mut buildings = Buildings::default();
        buildings
            .build(&GILDED_HALL, &mut Treasury::of_gold(GILDED_HALL.price))
            .unwrap();
        let keys = buildings.keys();
        assert_eq!(keys, ["gilded_hall"]);
        assert_eq!(Buildings::saved(&keys, true), buildings);
        let odd = [
            "temple".to_owned(),
            "gilded_hall".into(),
            "gilded_hall".into(),
        ];
        let read = Buildings::saved(&odd, false);
        assert_eq!(
            read.keys(),
            ["gilded_hall"],
            "unknown and doubled names left out"
        );
        assert!(!read.built_this_turn());
    }

    #[test]
    fn every_building_is_named_translated_and_after_its_parent() {
        for (index, building) in TREE.iter().enumerate() {
            assert_eq!(named(building.key), Some(*building));
            assert!(crate::game::locale::is_translated(building.name));
            match building.opens {
                Opens::Branch(kind) => {
                    assert!(kind.upgrade.is_some(), "{} opens a branch", building.key);
                }
                Opens::Spells(level) => assert!(
                    (2..=crate::game::world::spells::TOP_LEVEL).contains(&level),
                    "{} opens a level of spells past the first",
                    building.key
                ),
            }
            if let Some(parent) = building.needs {
                assert!(TREE[..index].contains(&parent), "{}", building.key);
            }
        }
    }
}
