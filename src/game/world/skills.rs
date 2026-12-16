//! Hero skills (docs/design.md, "Hero skills").
//!
//! Each level a hero gains lets it learn one skill: it is offered up to [`OFFERED`]
//! skills it has not learned yet, drawn at random, and takes one of them. The player
//! picks on the map; an AI hero takes the first of its offer in [`AI_PREFERENCE`]
//! order. A skill is learned once. Some strengthen the hero, some its whole squad in
//! battle, some work on the map, and some bring more experience or gold.
//!
//! The numbers are starting values to tune (*defaults* in docs/design.md); the
//! descriptions players read repeat them.

use super::battle::{Aid, Boons, Fighter};
use super::{path, turns};

/// How many skills a new level offers (fewer once fewer are left to learn).
pub const OFFERED: usize = 3;

/// Toughness: the hero's health, percent more.
pub const TOUGHNESS_HEALTH: u32 = 15;
/// Might: the hero's damage and healing, percent more.
pub const MIGHT_STRENGTH: u32 = 15;
/// Swiftness: the squad's initiative, percent more.
pub const SWIFTNESS_INITIATIVE: u32 = 10;
/// Shield wall: the squad takes this many percent less damage from blows.
pub const SHIELD_WALL_ARMOR: u32 = 10;
/// Pathfinder: movement points more each turn (two straight steps).
pub const PATHFINDER_MOVES: u32 = 2 * path::STRAIGHT;
/// Respite: the share of their whole health the squad regains as each of its side's
/// turns begins (percent).
pub const RESPITE_HEALTH: u32 = 10;
/// Mentor: the squad's experience from a battle, percent more.
pub const MENTOR_EXPERIENCE: u32 = 20;
/// Plunder: the gold a victory brings, percent more.
pub const PLUNDER_GOLD: u32 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skill {
    /// The hero's health: [`TOUGHNESS_HEALTH`].
    Toughness,
    /// The hero's blows and healing: [`MIGHT_STRENGTH`].
    Might,
    /// The squad's initiative: [`SWIFTNESS_INITIATIVE`].
    Swiftness,
    /// The squad's armor: [`SHIELD_WALL_ARMOR`].
    ShieldWall,
    /// Movement on the map: [`PATHFINDER_MOVES`].
    Pathfinder,
    /// The squad heals on the map: [`RESPITE_HEALTH`].
    Respite,
    /// The squad's experience: [`MENTOR_EXPERIENCE`].
    Mentor,
    /// Gold from victories: [`PLUNDER_GOLD`].
    Plunder,
}

/// What an AI hero takes first: the battle skills, the map's last (the AI does not
/// walk the map yet).
pub const AI_PREFERENCE: [Skill; 8] = [
    Skill::Toughness,
    Skill::Might,
    Skill::ShieldWall,
    Skill::Swiftness,
    Skill::Mentor,
    Skill::Respite,
    Skill::Pathfinder,
    Skill::Plunder,
];

impl Skill {
    pub const ALL: [Skill; 8] = [
        Skill::Toughness,
        Skill::Might,
        Skill::Swiftness,
        Skill::ShieldWall,
        Skill::Pathfinder,
        Skill::Respite,
        Skill::Mentor,
        Skill::Plunder,
    ];

    /// Its name (English: the translation key).
    pub fn name(self) -> &'static str {
        match self {
            Skill::Toughness => "Toughness",
            Skill::Might => "Might",
            Skill::Swiftness => "Swiftness",
            Skill::ShieldWall => "Shield Wall",
            Skill::Pathfinder => "Pathfinder",
            Skill::Respite => "Respite",
            Skill::Mentor => "Mentor",
            Skill::Plunder => "Plunder",
        }
    }

    /// What it does, in one short line (English: the translation key).
    pub fn description(self) -> &'static str {
        match self {
            Skill::Toughness => "The hero's health +15%",
            Skill::Might => "The hero's blows and healing +15%",
            Skill::Swiftness => "The whole squad's initiative +10%",
            Skill::ShieldWall => "The squad takes 10% less damage",
            Skill::Pathfinder => "+2 steps of movement each day",
            Skill::Respite => "The squad heals 10% each day",
            Skill::Mentor => "The squad gains 20% more experience",
            Skill::Plunder => "Victories bring 25% more gold",
        }
    }

    /// Its name in saves.
    pub fn key(self) -> &'static str {
        match self {
            Skill::Toughness => "toughness",
            Skill::Might => "might",
            Skill::Swiftness => "swiftness",
            Skill::ShieldWall => "shield_wall",
            Skill::Pathfinder => "pathfinder",
            Skill::Respite => "respite",
            Skill::Mentor => "mentor",
            Skill::Plunder => "plunder",
        }
    }

    /// The skill a save names, if it is one.
    pub fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|skill| skill.key() == key)
    }
}

/// `value` made `extra` percent more (rounded down).
pub fn more(value: u32, extra: u32) -> u32 {
    let grown = u64::from(value) * u64::from(100 + extra) / 100;
    u32::try_from(grown).unwrap_or(u32::MAX)
}

/// Up to [`OFFERED`] skills not in `learned`, in a random order drawn from `seed`.
pub fn offer(learned: &[Skill], seed: u64) -> Vec<Skill> {
    let mut left: Vec<Skill> = Skill::ALL
        .into_iter()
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
pub fn ai_pick(offered: &[Skill]) -> Option<Skill> {
    AI_PREFERENCE
        .into_iter()
        .find(|skill| offered.contains(skill))
}

/// A fighter of the squad of a hero who knows `skills`: the squad's skills, and the
/// hero's own if it is the hero. Toughness raises its whole health only: the caller
/// gives it the health it has.
pub fn strengthen(fighter: &mut Fighter, skills: &[Skill], hero: bool) {
    for skill in skills {
        match skill {
            Skill::Toughness if hero => {
                fighter.max_health = more(fighter.max_health, TOUGHNESS_HEALTH);
            }
            Skill::Might if hero => {
                fighter.damage = fighter.damage.map(|damage| more(damage, MIGHT_STRENGTH));
                if let Some(Aid::Heal(amount)) = fighter.aid {
                    fighter.aid = Some(Aid::Heal(more(amount, MIGHT_STRENGTH)));
                }
            }
            Skill::Swiftness => {
                fighter.initiative = more(fighter.initiative, SWIFTNESS_INITIATIVE);
            }
            Skill::ShieldWall => fighter.armor = SHIELD_WALL_ARMOR,
            _ => {}
        }
    }
}

/// The whole health of a hero who knows `skills`, `base` without them.
pub fn hero_health(base: u32, skills: &[Skill]) -> u32 {
    if skills.contains(&Skill::Toughness) {
        more(base, TOUGHNESS_HEALTH)
    } else {
        base
    }
}

/// The movement points each turn of a hero who knows `skills`.
pub fn move_points(skills: &[Skill]) -> u32 {
    if skills.contains(&Skill::Pathfinder) {
        turns::MOVE_POINTS + PATHFINDER_MOVES
    } else {
        turns::MOVE_POINTS
    }
}

/// The share of their whole health a hero who knows `skills` and its squad regain as
/// each of its side's turns begins (percent), if any.
pub fn respite(skills: &[Skill]) -> Option<u32> {
    skills.contains(&Skill::Respite).then_some(RESPITE_HEALTH)
}

/// What a battle brings the side of a hero who knows `skills` beyond the usual.
pub fn boons(skills: &[Skill]) -> Boons {
    Boons {
        experience: if skills.contains(&Skill::Mentor) {
            MENTOR_EXPERIENCE
        } else {
            0
        },
        gold: if skills.contains(&Skill::Plunder) {
            PLUNDER_GOLD
        } else {
            0
        },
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
    use crate::game::world::battle::{Reach, Side};
    use crate::game::world::squad::Cell;

    #[test]
    fn an_offer_holds_three_different_skills_not_yet_learned() {
        for seed in 0..50 {
            let learned = [Skill::Might, Skill::Plunder];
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
        let all_but_two = &Skill::ALL[..6];
        let last = offer(all_but_two, 7);
        assert_eq!(last.len(), 2, "fewer once fewer are left");
        assert!(offer(&Skill::ALL, 7).is_empty());
    }

    #[test]
    fn offers_vary_with_the_seed() {
        let firsts: Vec<Skill> = (0..40).map(|seed| offer(&[], seed)[0]).collect();
        for skill in Skill::ALL {
            assert!(
                firsts.contains(&skill),
                "{skill:?} is offered first sometimes"
            );
        }
    }

    #[test]
    fn the_ai_takes_a_battle_skill_first() {
        let offered = [Skill::Plunder, Skill::Swiftness, Skill::Pathfinder];
        assert_eq!(ai_pick(&offered), Some(Skill::Swiftness));
        assert_eq!(ai_pick(&[Skill::Plunder]), Some(Skill::Plunder));
        assert_eq!(ai_pick(&[]), None);
    }

    #[test]
    fn save_names_read_back() {
        for skill in Skill::ALL {
            assert_eq!(Skill::named(skill.key()), Some(skill));
        }
        assert_eq!(Skill::named("flight"), None);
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
        let all = Skill::ALL;
        let mut hero = fighter();
        strengthen(&mut hero, &all, true);
        assert_eq!(hero.max_health, 115);
        assert_eq!(hero.damage, [23, 46]);
        assert_eq!(hero.aid, Some(Aid::Heal(34)));
        assert_eq!(hero.initiative, 55);
        assert_eq!(hero.armor, SHIELD_WALL_ARMOR);

        let mut unit = fighter();
        strengthen(&mut unit, &all, false);
        assert_eq!(
            (unit.max_health, unit.damage),
            (100, [20, 40]),
            "the hero's own"
        );
        assert_eq!(unit.aid, Some(Aid::Heal(30)));
        assert_eq!((unit.initiative, unit.armor), (55, SHIELD_WALL_ARMOR));

        let mut plain = fighter();
        strengthen(&mut plain, &[], true);
        assert_eq!(plain, fighter());
    }

    #[test]
    fn map_and_spoils_skills() {
        assert_eq!(hero_health(200, &[Skill::Toughness]), 230);
        assert_eq!(hero_health(200, &[Skill::Might]), 200);
        assert_eq!(move_points(&[]), turns::MOVE_POINTS);
        assert_eq!(
            move_points(&[Skill::Pathfinder]),
            turns::MOVE_POINTS + 2 * path::STRAIGHT
        );
        assert_eq!(respite(&[Skill::Respite]), Some(10));
        assert_eq!(respite(&[Skill::Mentor]), None);
        assert_eq!(
            boons(&[Skill::Mentor, Skill::Plunder]),
            Boons {
                experience: 20,
                gold: 25
            }
        );
        assert_eq!(boons(&[]), Boons::default());
        assert_eq!((share_of(150, 10), share_of(5, 10)), (15, 1));
    }
}
