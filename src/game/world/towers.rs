//! Wizard's towers on the map (docs/design.md "Wizard's towers"): each sells the spells
//! the map gives it, the faction's own and neutral ones, for gold (see
//! [`super::spells::Spellbook::buy`]). A spell is knowledge: bought, it stays on sale for
//! others. A hero of the player's buys by standing on the tower's tile.

use super::spells::Spell;

/// The most spells a tower sells: the stall shows them on one page.
pub const MOST_SPELLS: usize = 6;

/// A wizard's tower on its tile and the spells it sells, in the order it shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tower {
    pub tile: (usize, usize),
    spells: Vec<&'static Spell>,
}

impl Tower {
    /// What the map calls it (its sign, the hovered tile's line).
    pub const NAME: &'static str = "Wizard's Tower";

    /// A tower selling `spells`: the first [`MOST_SPELLS`], each once.
    pub fn new(tile: (usize, usize), spells: impl IntoIterator<Item = &'static Spell>) -> Self {
        let mut sold: Vec<&'static Spell> = Vec::new();
        for spell in spells {
            if sold.contains(&spell) {
                tracing::warn!(spell = spell.key, ?tile, "a tower lists a spell twice");
            } else if sold.len() == MOST_SPELLS {
                tracing::error!(spell = spell.key, ?tile, "a tower sells too many spells");
            } else {
                sold.push(spell);
            }
        }
        Self { tile, spells: sold }
    }

    pub fn spells(&self) -> &[&'static Spell] {
        &self.spells
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::samples::{HAILSTORM, HAWKS_EYE};
    use crate::game::world::spells::every_spell;

    #[test]
    fn a_tower_sells_each_spell_once_and_at_most_a_page() {
        let tower = Tower::new((5, 5), [*HAWKS_EYE, *HAILSTORM, *HAWKS_EYE]);
        assert_eq!(tower.spells(), [*HAWKS_EYE, *HAILSTORM]);
        let full = Tower::new((5, 5), every_spell());
        assert_eq!(full.spells().len(), MOST_SPELLS);
        assert!(crate::game::locale::is_translated(Tower::NAME));
    }
}
