//! A spy's deeds (docs/design.md "Spies"). A spy is a hero that walks alone, leading
//! nobody (see [`super::squad`]); standing next to someone else's hero, city or capital it
//! may scout it, steal from its side's treasury or poison its squad or garrison, one deed
//! a turn. Scouting always works; stealing and poisoning work [`SUCCESS_IN_TEN`] times in
//! ten, and a spy caught at it is put to death. Stealing and poisoning need a side at war
//! (or, for poison, a neutral); scouting may look at anyone.
//!
//! The numbers are starting values (*defaults*).

use super::diplomacy::Diplomacy;

/// What a spy does to its mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    /// Looks at its squad or garrison and round it (the fog lifts).
    Scout,
    /// Takes a share of its side's gold.
    Steal,
    /// Takes a share of each of its fighters' health.
    Poison,
}

impl Deed {
    /// In the order the spy's window offers them.
    pub const ALL: [Deed; 3] = [Deed::Scout, Deed::Steal, Deed::Poison];
}

/// *Default:* out of ten, how often stealing and poisoning work.
pub const SUCCESS_IN_TEN: u64 = 7;
/// *Default:* a theft takes this part of the side's gold: a fifth.
pub const STEAL_PART: u32 = 5;
/// *Default:* the share of each fighter's whole health poison takes, percent (it
/// never kills: see [`super::squad::sapped`]).
pub const POISON_PERCENT: u32 = 25;
/// *Default:* how far round its mark scouting lifts the fog, in tiles (a figure sees
/// [`super::fog::SIGHT_RADIUS`]).
pub const SCOUT_RADIUS: f32 = 8.0;

/// Whose a spy's mark is and what stands in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// Its side; `None` for a neutral (a guard, or a city nobody holds).
    pub side: Option<usize>,
    /// Whether anyone stands in it to poison (a city's garrison may be empty).
    pub fighters: bool,
}

/// Whether a spy of `spy_side` may do `deed` to `mark` under `diplomacy`: anyone not its
/// own may be scouted; stealing needs a side at war (neutrals keep no treasury), and
/// poison someone hostile with fighters to poison.
pub fn allowed(deed: Deed, spy_side: usize, mark: Mark, diplomacy: &Diplomacy) -> bool {
    let others = mark.side != Some(spy_side);
    let hostile = diplomacy.hostile(Some(spy_side), mark.side);
    match deed {
        Deed::Scout => others,
        Deed::Steal => others && hostile && mark.side.is_some(),
        Deed::Poison => others && hostile && mark.fighters,
    }
}

/// Whether `deed` works with the draw `seed` (the same seed, the same outcome).
pub fn succeeds(deed: Deed, seed: u64) -> bool {
    match deed {
        Deed::Scout => true,
        Deed::Steal | Deed::Poison => mix(seed) % 10 < SUCCESS_IN_TEN,
    }
}

/// The gold a theft takes from a treasury holding `gold`.
pub fn loot(gold: u32) -> u32 {
    gold / STEAL_PART
}

/// SplitMix64's finalizer: nearby seeds (a clock's) draw far apart.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::diplomacy::Stance;

    const ORDER: usize = 0;
    const FORGE: usize = 1;

    fn mark(side: Option<usize>, fighters: bool) -> Mark {
        Mark { side, fighters }
    }

    #[test]
    fn at_war_every_deed_is_open_against_the_other_side() {
        let war = Diplomacy::default();
        for deed in Deed::ALL {
            assert!(
                allowed(deed, ORDER, mark(Some(FORGE), true), &war),
                "{deed:?}"
            );
            // Never against its own side.
            assert!(
                !allowed(deed, ORDER, mark(Some(ORDER), true), &war),
                "{deed:?}"
            );
        }
        // An empty garrison has nobody to poison, but its side's gold can be stolen.
        assert!(!allowed(
            Deed::Poison,
            ORDER,
            mark(Some(FORGE), false),
            &war
        ));
        assert!(allowed(Deed::Steal, ORDER, mark(Some(FORGE), false), &war));
    }

    #[test]
    fn neutrals_are_scouted_and_poisoned_but_keep_no_gold() {
        let war = Diplomacy::default();
        let guard = mark(None, true);
        assert!(allowed(Deed::Scout, ORDER, guard, &war));
        assert!(allowed(Deed::Poison, ORDER, guard, &war));
        assert!(!allowed(Deed::Steal, ORDER, guard, &war));
    }

    #[test]
    fn a_treaty_leaves_only_scouting() {
        for stance in [Stance::Peace, Stance::Alliance] {
            let mut diplomacy = Diplomacy::default();
            diplomacy.agree(stance, 3);
            let forge = mark(Some(FORGE), true);
            assert!(allowed(Deed::Scout, ORDER, forge, &diplomacy), "{stance:?}");
            assert!(
                !allowed(Deed::Steal, ORDER, forge, &diplomacy),
                "{stance:?}"
            );
            assert!(
                !allowed(Deed::Poison, ORDER, forge, &diplomacy),
                "{stance:?}"
            );
            // Neutrals are still fair game.
            assert!(allowed(Deed::Poison, ORDER, mark(None, true), &diplomacy));
        }
    }

    #[test]
    fn scouting_always_works_the_rest_seven_times_in_ten() {
        assert!((0..1000).all(|seed| succeeds(Deed::Scout, seed)));
        for deed in [Deed::Steal, Deed::Poison] {
            let worked = (0..10_000).filter(|&seed| succeeds(deed, seed)).count();
            assert!((6_700..7_300).contains(&worked), "{deed:?}: {worked}");
            // The same seed, the same outcome.
            assert_eq!(succeeds(deed, 42), succeeds(deed, 42));
        }
    }

    #[test]
    fn a_theft_takes_a_fifth_of_the_gold() {
        assert_eq!(loot(0), 0);
        assert_eq!(loot(4), 0);
        assert_eq!(loot(500), 100);
        assert_eq!(loot(749), 149);
    }
}
