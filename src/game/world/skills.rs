//! Hero skills (docs/design.md, "Hero skills").
//!
//! Each level a hero gains lets it learn one skill: it is offered up to [`OFFERED`]
//! skills it has not learned yet, drawn at random, and takes one of them. The player
//! picks on the map; an AI hero takes what comes first in its order
//! ([`Skill::ai_place`]). A skill is learned once. Some strengthen the hero, some its
//! whole squad in battle, some work on the map, and some bring more experience or gold.
//! Skills that do the same add up.
//!
//! The skills, their numbers and texts are in `assets/data/skills.toml` (see
//! [`super::data`]): starting values to tune (*defaults* in docs/design.md).

use serde::Deserialize;

use super::battle::{Boons, Fighter};
use super::{data, path, turns};

/// How many skills a new level offers (fewer once fewer are left to learn).
pub const OFFERED: usize = 3;

/// What a skill does for the hero who knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillEffect {
    /// The hero's whole health, percent more.
    HeroHealth(u32),
    /// The hero's damage and healing, percent more.
    HeroStrength(u32),
    /// The squad's initiative, percent more.
    SquadInitiative(u32),
    /// The squad takes this many percent less damage from blows.
    SquadArmor(u32),
    /// Straight steps over open ground more each turn.
    Steps(u32),
    /// The share of their whole health the squad regains as each of its side's turns
    /// begins (percent).
    SquadHeals(u32),
    /// The squad's experience from a battle, percent more.
    Experience(u32),
    /// The gold a victory brings, percent more.
    Gold(u32),
}

impl SkillEffect {
    /// Its number, for the text players read.
    pub fn amount(self) -> u32 {
        match self {
            Self::HeroHealth(amount)
            | Self::HeroStrength(amount)
            | Self::SquadInitiative(amount)
            | Self::SquadArmor(amount)
            | Self::Steps(amount)
            | Self::SquadHeals(amount)
            | Self::Experience(amount)
            | Self::Gold(amount) => amount,
        }
    }
}

#[derive(Debug)]
pub struct Skill {
    /// Its name in saves.
    pub key: &'static str,
    /// The English name, a key into the interface languages.
    pub name: &'static str,
    /// What it does, in one short line (English: a key into the interface languages).
    pub description: &'static str,
    pub does: SkillEffect,
    /// The lower, the sooner an AI hero takes it.
    pub ai_place: usize,
}

// Skills are told apart by their key, the name saves keep.
impl PartialEq for Skill {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Skill {}

/// Every skill, as their file lists them.
pub fn all() -> &'static [Skill] {
    &data::get().skills
}

/// The skill a save names, if it is one.
pub fn named(key: &str) -> Option<&'static Skill> {
    all().iter().find(|skill| skill.key == key)
}

/// The numbers of those of `skills` that do what `amount` asks for, together.
fn sum(skills: &[&Skill], amount: impl Fn(SkillEffect) -> Option<u32>) -> u32 {
    skills.iter().filter_map(|skill| amount(skill.does)).sum()
}

/// `value` made `extra` percent more (rounded down).
pub fn more(value: u32, extra: u32) -> u32 {
    let grown = u64::from(value) * u64::from(100 + extra) / 100;
    u32::try_from(grown).unwrap_or(u32::MAX)
}

/// Up to [`OFFERED`] skills not in `learned`, in a random order drawn from `seed`.
pub fn offer(learned: &[&Skill], seed: u64) -> Vec<&'static Skill> {
    let mut left: Vec<&'static Skill> = all()
        .iter()
        .filter(|skill| !learned.contains(skill))
        .collect();
    let mut state = seed;
    let mut offered = Vec::with_capacity(OFFERED);
    while offered.len() < OFFERED && !left.is_empty() {
        let at = (splitmix(&mut state) % left.len() as u64) as usize;
        offered.push(left.swap_remove(at));
    }
    offered
}

/// The skill an AI hero takes from `offered`.
pub fn ai_pick(offered: &[&'static Skill]) -> Option<&'static Skill> {
    offered.iter().copied().min_by_key(|skill| skill.ai_place)
}

/// A fighter of the squad of a hero who knows `skills`: the squad's skills, and the
/// hero's own if it is the hero. A skill that raises its whole health raises that only:
/// the caller gives it the health it has.
pub fn strengthen(fighter: &mut Fighter, skills: &[&Skill], hero: bool) {
    if hero {
        fighter.max_health = hero_health(fighter.max_health, skills);
        let strength = sum(skills, |does| match does {
            SkillEffect::HeroStrength(percent) => Some(percent),
            _ => None,
        });
        fighter.damage = fighter.damage.map(|damage| more(damage, strength));
        fighter.aid = (fighter.aid).map(|aid| aid.healing(|amount| more(amount, strength)));
    }
    let initiative = sum(skills, |does| match does {
        SkillEffect::SquadInitiative(percent) => Some(percent),
        _ => None,
    });
    fighter.initiative = more(fighter.initiative, initiative);
    fighter.armor += sum(skills, |does| match does {
        SkillEffect::SquadArmor(percent) => Some(percent),
        _ => None,
    });
}

/// The whole health of a hero who knows `skills`, `base` without them.
pub fn hero_health(base: u32, skills: &[&Skill]) -> u32 {
    let extra = sum(skills, |does| match does {
        SkillEffect::HeroHealth(percent) => Some(percent),
        _ => None,
    });
    more(base, extra)
}

/// The movement points each turn of a hero who knows `skills`.
pub fn move_points(skills: &[&Skill]) -> u32 {
    let steps = sum(skills, |does| match does {
        SkillEffect::Steps(steps) => Some(steps),
        _ => None,
    });
    turns::MOVE_POINTS + steps * path::STRAIGHT
}

/// The share of their whole health a hero who knows `skills` and its squad regain as
/// each of its side's turns begins (percent), if any.
pub fn respite(skills: &[&Skill]) -> Option<u32> {
    let percent = sum(skills, |does| match does {
        SkillEffect::SquadHeals(percent) => Some(percent),
        _ => None,
    });
    (percent > 0).then_some(percent)
}

/// What a battle brings the side of a hero who knows `skills` beyond the usual.
pub fn boons(skills: &[&Skill]) -> Boons {
    Boons {
        experience: sum(skills, |does| match does {
            SkillEffect::Experience(percent) => Some(percent),
            _ => None,
        }),
        gold: sum(skills, |does| match does {
            SkillEffect::Gold(percent) => Some(percent),
            _ => None,
        }),
    }
}

/// `amount` percent of `whole` (at least 1 of anything), for healing.
pub fn share_of(whole: u32, amount: u32) -> u32 {
    (u64::from(whole) * u64::from(amount) / 100).max(1) as u32
}

/// splitmix64: a well-spread number from each step of `state`.
fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut mixed = *state;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::battle::{Aid, Reach, Side};
    use crate::game::world::squad::Cell;

    fn skill(key: &str) -> &'static Skill {
        named(key).expect("a known skill")
    }

    #[test]
    fn an_offer_holds_three_different_skills_not_yet_learned() {
        for seed in 0..50 {
            let learned = [skill("might"), skill("plunder")];
            let offered = offer(&learned, seed);
            assert_eq!(offered.len(), OFFERED);
            for (index, skill) in offered.iter().enumerate() {
                assert!(!learned.contains(skill));
                assert!(!offered[..index].contains(skill), "no skill twice");
            }
            assert_eq!(
                offer(&learned, seed),
                offered,
                "the same seed, the same offer"
            );
        }
        let every: Vec<&Skill> = all().iter().collect();
        let last = offer(&every[2..], 7);
        assert_eq!(last.len(), 2, "fewer once fewer are left");
        assert!(offer(&every, 7).is_empty());
    }

    #[test]
    fn offers_vary_with_the_seed() {
        let firsts: Vec<&Skill> = (0..40).map(|seed| offer(&[], seed)[0]).collect();
        for skill in all() {
            assert!(
                firsts.contains(&skill),
                "{} is offered first sometimes",
                skill.key
            );
        }
    }

    #[test]
    fn the_ai_takes_a_battle_skill_first() {
        let offered = [skill("plunder"), skill("swiftness"), skill("pathfinder")];
        assert_eq!(ai_pick(&offered), Some(skill("swiftness")));
        assert_eq!(ai_pick(&[skill("plunder")]), Some(skill("plunder")));
        assert_eq!(ai_pick(&[]), None);
    }

    #[test]
    fn save_names_read_back() {
        for skill in all() {
            assert_eq!(named(skill.key), Some(skill));
        }
        assert_eq!(named("flight"), None);
    }

    fn fighter() -> Fighter {
        let mut fighter = Fighter::of(
            &crate::game::world::figure::PALADIN,
            1,
            Side::Player,
            Cell::FRONT_MIDDLE,
            1000,
        );
        fighter.damage = [20, 40];
        fighter.initiative = 50;
        fighter.max_health = 100;
        fighter.aid = Some(Aid::Heal(30));
        fighter.reach = Reach::Melee;
        fighter
    }

    #[test]
    fn the_heros_skills_strengthen_the_hero_and_the_squads_everyone() {
        let all: Vec<&Skill> = all().iter().collect();
        let mut hero = fighter();
        strengthen(&mut hero, &all, true);
        assert_eq!(hero.max_health, 115);
        assert_eq!(hero.damage, [23, 46]);
        assert_eq!(hero.aid, Some(Aid::Heal(34)));
        assert_eq!(hero.initiative, 55);
        assert_eq!(hero.armor, 10);

        let mut unit = fighter();
        strengthen(&mut unit, &all, false);
        assert_eq!(
            (unit.max_health, unit.damage),
            (100, [20, 40]),
            "the hero's own"
        );
        assert_eq!(unit.aid, Some(Aid::Heal(30)));
        assert_eq!((unit.initiative, unit.armor), (55, 10));

        let mut plain = fighter();
        strengthen(&mut plain, &[], true);
        assert_eq!(plain, fighter());
    }

    #[test]
    fn map_and_spoils_skills() {
        assert_eq!(hero_health(200, &[skill("toughness")]), 230);
        assert_eq!(hero_health(200, &[skill("might")]), 200);
        assert_eq!(move_points(&[]), turns::MOVE_POINTS);
        assert_eq!(
            move_points(&[skill("pathfinder")]),
            turns::MOVE_POINTS + 2 * path::STRAIGHT
        );
        assert_eq!(respite(&[skill("respite")]), Some(10));
        assert_eq!(respite(&[skill("mentor")]), None);
        assert_eq!(
            boons(&[skill("mentor"), skill("plunder")]),
            Boons {
                experience: 20,
                gold: 25
            }
        );
        assert_eq!(boons(&[]), Boons::default());
        assert_eq!((share_of(150, 10), share_of(5, 10)), (15, 1));
    }
}
