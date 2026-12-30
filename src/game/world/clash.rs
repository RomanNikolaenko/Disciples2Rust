//! Battles on the map's terms: who lines up in one, what one leaves the squads and
//! garrisons with, and the battles the rival fights out of sight (against neutrals and
//! garrisons, decided by the rules alone; see docs/design.md "Rival").
//!
//! The battle screen (see [`super::battle_view`]) lines its fighters up and settles
//! them here too, so a shown battle and one out of sight follow the same rules.

use super::battle::{Battle, Fighter, MOST_ARMOR, Outcome, Retreating, Side};
use super::experience::{self, Branches, Rank};
use super::figure::{Figure, FigureKind};
use super::skills::{self, Skill};
use super::squad::{Garrison, Unit};
use super::turns::Owner;

/// The battles the rival fights in its head before it attacks (their seeds): it attacks
/// when it wins more than half of them.
const TRIALS: [u64; 3] = [1, 2, 3];

/// `armor` with `guard` more (a city's or a spell's), up to [`MOST_ARMOR`]; armor already
/// above that stays.
pub fn guarded(armor: u32, guard: u32) -> u32 {
    if guard == 0 {
        armor
    } else {
        (armor + guard).min(MOST_ARMOR).max(armor)
    }
}

/// One side of a battle.
#[derive(Clone, Copy)]
pub enum Party<'a> {
    /// A hero leading its squad: its skills strengthen them, its items it, and a spell's
    /// ward guards them all.
    Hero(&'a Figure),
    /// Units nobody leads (a city's garrison, the capital's, the guard of ruins), each
    /// gaining `guard` armor.
    Garrison { garrison: &'a Garrison, guard: u32 },
}

impl Party<'_> {
    /// How it takes to leaving a battle: nobody leaves the walls they guard, and neutrals
    /// only when they are scared off.
    pub fn retreating(&self) -> Retreating {
        match self {
            Party::Hero(figure) if figure.owner() == Owner::Neutral => Retreating::Unwilling,
            Party::Hero(_) => Retreating::Freely,
            Party::Garrison { .. } => Retreating::Never,
        }
    }
}

/// The fighters `party` brings to `side`: its leader first, if it has one, then its
/// units in its squad's order, each with its index there (`None`: the leader).
pub fn line_up(party: Party, side: Side) -> Vec<(Fighter, Option<usize>)> {
    match party {
        Party::Hero(figure) => {
            let mut leader = figure.fighter(side);
            leader.armor = guarded(leader.armor, figure.ward);
            line_up_units(
                Some(leader),
                figure.squad.units(),
                &figure.skills,
                figure.ward,
                side,
            )
        }
        Party::Garrison { garrison, guard } => {
            line_up_units(None, garrison.units(), &[], guard, side)
        }
    }
}

/// `leader` (already as it fights) and then `units`, strengthened by the leader's
/// `skills` and gaining `guard` armor, for `side`.
fn line_up_units(
    leader: Option<Fighter>,
    units: &[Unit],
    skills: &[&Skill],
    guard: u32,
    side: Side,
) -> Vec<(Fighter, Option<usize>)> {
    let mut line: Vec<(Fighter, Option<usize>)> =
        leader.into_iter().map(|leader| (leader, None)).collect();
    for (index, unit) in units.iter().enumerate() {
        let mut fighter = Fighter::of(unit.kind, unit.rank.level, side, unit.cell(), unit.health);
        skills::strengthen(&mut fighter, skills, false);
        fighter.armor = guarded(fighter.armor, guard);
        line.push((fighter, Some(index)));
    }
    line
}

/// A side's fighters as a battle left them: each one's index in the battle, the
/// fighter, and its unit's index in its squad (`None`: the leader).
pub type Fought<'a> = [(usize, &'a Fighter, Option<usize>)];

/// The fighters of `side` in `rules`, `units` holding each fighter's unit index (see
/// [`line_up`]).
pub fn fought<'a>(
    rules: &'a Battle,
    units: &[Option<usize>],
    side: Side,
) -> Vec<(usize, &'a Fighter, Option<usize>)> {
    rules
        .fighters()
        .iter()
        .zip(units)
        .enumerate()
        .filter(|(_, (fighter, _))| fighter.side == side)
        .map(|(at, (fighter, unit))| (at, fighter, *unit))
        .collect()
}

/// The experience `fighter`, of `kind` at `rank`, takes of the `points` it earned: one that
/// left the battle does not grow by it.
pub fn learned(fighter: &Fighter, kind: &FigureKind, rank: Rank, points: u32) -> u32 {
    if fighter.fled {
        experience::short_of_growing(kind, rank, points)
    } else {
        points
    }
}

/// What the battle left the `units` of a squad or a garrison with, for its `after_battle`:
/// each one's health, and the experience it takes.
fn unit_results(units: &[Unit], ours: &Fought, points: impl Fn(usize) -> u32) -> Vec<(u32, u32)> {
    (ours.iter())
        .filter_map(|&(at, fighter, unit)| {
            let points = match units.get(unit?) {
                Some(unit) => learned(fighter, unit.kind, unit.rank, points(at)),
                None => points(at),
            };
            Some((fighter.health, points))
        })
        .collect()
}

/// What a battle leaves `figure`'s side with, `ours` its fighters and `points` the
/// experience the fighter at an index takes. When none of them lives, the figure is
/// left without health (for the caller to take off the map) and `None` is returned.
/// Otherwise the leader keeps the health it has (at least 1: a leader that fell while
/// its squad held gets back up) and gains its experience, and its squad's units theirs,
/// growing along `branches` (the fallen leave the squad); returns how many units grew.
/// Those that left the battle learn, but do not grow by it.
pub fn settle_hero(
    figure: &mut Figure,
    ours: &Fought,
    points: impl Fn(usize) -> u32,
    branches: Branches,
) -> Option<usize> {
    if !ours.iter().any(|(_, fighter, _)| fighter.is_alive()) {
        figure.health = 0;
        return None;
    }
    figure.health = 1;
    let results = unit_results(figure.squad.units(), ours, &points);
    if let Some(&(at, fighter, _)) = ours.iter().find(|(_, _, unit)| unit.is_none()) {
        figure.health = fighter.health.max(1);
        figure.gain_experience(learned(fighter, figure.kind(), figure.rank, points(at)));
    }
    let grew = figure
        .squad
        .after_battle(&results, branches)
        .into_iter()
        .filter(|growth| growth.grew())
        .count();
    Some(grew)
}

/// What a battle leaves `garrison` with, as [`settle_hero`] does for a squad; returns
/// whether it fell to the last fighter.
pub fn settle_garrison(
    garrison: &mut Garrison,
    ours: &Fought,
    points: impl Fn(usize) -> u32,
    branches: Branches,
) -> bool {
    let fell = !ours.iter().any(|(_, fighter, _)| fighter.is_alive());
    let results = unit_results(garrison.units(), ours, points);
    garrison.after_battle(&results, branches);
    fell
}

/// Whom the rival attacks out of sight, changed by the battle.
pub enum Defender<'a> {
    /// A neutral figure and its squad.
    Hero(&'a mut Figure),
    /// A garrison nobody leads, its defenders gaining `guard` armor.
    Garrison {
        garrison: &'a mut Garrison,
        guard: u32,
    },
}

/// How a battle out of sight ended: who still lives, and who won (nobody, if it was called
/// off). A side that lost and lives left the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clash {
    pub attacker_stands: bool,
    pub defender_stands: bool,
    pub winner: Option<Winner>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Winner {
    Attacker,
    Defender,
}

/// Who won a battle in which the attacker fought on the enemy's side.
fn winner(outcome: Option<Outcome>) -> Option<Winner> {
    outcome.map(|outcome| match outcome {
        Outcome::Victory => Winner::Defender,
        Outcome::Defeat | Outcome::Retreat => Winner::Attacker,
    })
}

/// The rival's `attacker` fights `defender` out of sight: the rules decide it, every
/// fighter doing what it would on its own (see [`Battle::play_out`]). The attacker
/// fights on the enemy's side, so its hero uses its supplies as it sees fit (the
/// defender's hero does not). Both come out as from a shown battle: the leader's and
/// units' health and experience, the fallen gone (see [`settle_hero`]); the defenders
/// grow along `branches`, the rival's units along every branch. `seed` draws the battle.
pub fn fight_out(
    attacker: &mut Figure,
    mut defender: Defender,
    branches: Branches,
    seed: u64,
) -> Clash {
    let party = match &defender {
        Defender::Hero(figure) => Party::Hero(figure),
        Defender::Garrison { garrison, guard } => Party::Garrison {
            garrison,
            guard: *guard,
        },
    };
    let retreating = [party.retreating(), Party::Hero(attacker).retreating()];
    let (fighters, units): (Vec<Fighter>, Vec<Option<usize>>) = line_up(party, Side::Player)
        .into_iter()
        .chain(line_up(Party::Hero(attacker), Side::Enemy))
        .unzip();
    let mut rules = Battle::new(fighters, seed);
    rules.set_retreating(Side::Player, retreating[0]);
    rules.set_retreating(Side::Enemy, retreating[1]);
    rules.set_boons(Side::Enemy, skills::boons(&attacker.skills));
    if let Defender::Hero(figure) = &defender {
        rules.set_boons(Side::Player, skills::boons(&figure.skills));
    }
    // The supplies the leaders used leave their bags.
    for (user, effect) in rules.play_out() {
        if units.get(user).is_none_or(Option::is_some) {
            continue;
        }
        match (rules.fighters()[user].side, &mut defender) {
            (Side::Enemy, _) => {
                attacker.gear.use_up(effect);
            }
            (Side::Player, Defender::Hero(figure)) => {
                figure.gear.use_up(effect);
            }
            (Side::Player, Defender::Garrison { .. }) => {}
        }
    }
    let spoils = rules.spoils();
    let points = |at: usize| spoils.experience_of(at);
    let attacker_stands = settle_hero(
        attacker,
        &fought(&rules, &units, Side::Enemy),
        points,
        Branches::Open,
    )
    .is_some();
    let ours = fought(&rules, &units, Side::Player);
    let defender_stands = match defender {
        Defender::Hero(figure) => settle_hero(figure, &ours, points, branches).is_some(),
        Defender::Garrison { garrison, .. } => !settle_garrison(garrison, &ours, points, branches),
    };
    tracing::info!(
        outcome = ?rules.outcome(),
        rounds = rules.round(),
        attacker_stands,
        defender_stands,
        "a battle out of sight"
    );
    Clash {
        attacker_stands,
        defender_stands,
        winner: winner(rules.outcome()),
    }
}

/// Whether the rival's `attacker` takes its squad to be the stronger against
/// `defender`: it wins more than half of the battles it fights in its head (as
/// [`fight_out`] fights them; nothing changes).
pub fn stronger(attacker: &Figure, defender: Party) -> bool {
    let retreating = [defender.retreating(), Party::Hero(attacker).retreating()];
    let fighters: Vec<Fighter> = line_up(defender, Side::Player)
        .into_iter()
        .chain(line_up(Party::Hero(attacker), Side::Enemy))
        .map(|(fighter, _)| fighter)
        .collect();
    wins_most(&fighters, retreating)
}

/// A rough measure of how strong `party` is, for weighing whole sides against each
/// other (see [`super::diplomacy`]): each of its fighters' health times its average blow
/// (a healer's blow counts as 1), summed.
pub fn might(party: Party) -> u64 {
    line_up(party, Side::Player)
        .into_iter()
        .map(|(fighter, _)| {
            let blow = (u64::from(fighter.damage[0]) + u64::from(fighter.damage[1])) / 2;
            u64::from(fighter.health) * blow.max(1)
        })
        .sum()
}

/// Whether the enemy's side of `fighters` (the attacker's) wins more than half of the
/// [`TRIALS`]; `retreating` is how the player's side and the enemy's take to leaving.
fn wins_most(fighters: &[Fighter], retreating: [Retreating; 2]) -> bool {
    let won = TRIALS
        .iter()
        .filter(|&&seed| {
            let mut trial = Battle::new(fighters.to_vec(), seed);
            trial.set_retreating(Side::Player, retreating[0]);
            trial.set_retreating(Side::Enemy, retreating[1]);
            trial.play_out();
            winner(trial.outcome()) == Some(Winner::Attacker)
        })
        .count();
    2 * won > TRIALS.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::battle::Reach;
    use crate::game::world::figure::kind_named;
    use crate::game::world::squad::Cell;

    fn garrison(units: &[(&str, &str)]) -> Garrison {
        let mut garrison = Garrison::default();
        for (kind, cell) in units {
            garrison.add_named(kind, cell, None).unwrap();
        }
        garrison
    }

    #[test]
    fn might_grows_with_the_fighters_health_and_blows() {
        let one = garrison(&[("aegis_knight", "front middle")]);
        let two = garrison(&[
            ("aegis_knight", "front middle"),
            ("aegis_knight", "front top"),
        ]);
        let might = |garrison: &Garrison| might(Party::Garrison { garrison, guard: 0 });
        assert!(might(&one) > 0);
        assert_eq!(might(&two), 2 * might(&one));
        assert_eq!(might(&Garrison::default()), 0);
    }

    #[test]
    fn a_ward_or_a_city_guards_up_to_the_cap() {
        assert_eq!(guarded(20, 0), 20);
        assert_eq!(guarded(20, 25), 45, "a spell's ward adds to the armor");
        assert_eq!(guarded(80, 25), MOST_ARMOR);
        assert_eq!(guarded(95, 25), 95, "never less than without it");
    }

    #[test]
    fn a_garrison_lines_up_with_its_guard_as_armor() {
        let guard = garrison(&[
            ("stonebound_sentinel", "front middle"),
            ("crimson_harbinger", "back middle"),
        ]);
        let bare = line_up(
            Party::Garrison {
                garrison: &guard,
                guard: 0,
            },
            Side::Enemy,
        );
        let walled = line_up(
            Party::Garrison {
                garrison: &guard,
                guard: 20,
            },
            Side::Enemy,
        );
        assert_eq!(bare.len(), 2);
        assert_eq!(
            bare.iter().map(|(_, unit)| *unit).collect::<Vec<_>>(),
            [Some(0), Some(1)],
            "units only, in the garrison's order"
        );
        for ((plain, _), (strong, _)) in bare.iter().zip(&walled) {
            assert_eq!(plain.side, Side::Enemy);
            assert_eq!(strong.armor, guarded(plain.armor, 20));
        }
        assert_eq!(bare[0].0.cell, Cell::parse("front middle").unwrap());
    }

    #[test]
    fn a_garrison_comes_out_of_a_battle_with_its_wounds_and_without_its_dead() {
        let mut guard = garrison(&[
            ("stonebound_sentinel", "front middle"),
            ("crimson_harbinger", "back middle"),
        ]);
        let (fighters, units): (Vec<Fighter>, Vec<Option<usize>>) = line_up(
            Party::Garrison {
                garrison: &guard,
                guard: 0,
            },
            Side::Player,
        )
        .into_iter()
        .unzip();
        let mut fallen = fighters[0].clone();
        fallen.health = 0;
        let mut wounded = fighters[1].clone();
        wounded.health = 7;
        let ours = [(0, &fallen, units[0]), (1, &wounded, units[1])];
        assert!(!settle_garrison(&mut guard, &ours, |_| 0, Branches::Open));
        assert_eq!(guard.units().len(), 1);
        assert_eq!(guard.units()[0].health, 7);
        let mut dead = wounded.clone();
        dead.health = 0;
        let ours = [(0, &dead, Some(0))];
        assert!(settle_garrison(&mut guard, &ours, |_| 0, Branches::Open));
        assert!(guard.units().is_empty());
    }

    #[test]
    fn one_that_left_the_battle_lives_and_learns_short_of_growing() {
        let mut guard = garrison(&[
            ("stonebound_sentinel", "front middle"),
            ("crimson_harbinger", "back middle"),
        ]);
        let party = Party::Garrison {
            garrison: &guard,
            guard: 0,
        };
        let (mut fighters, units): (Vec<Fighter>, Vec<Option<usize>>) =
            line_up(party, Side::Player).into_iter().unzip();
        fighters[1].health = 0;
        fighters[0].fled = true;
        let ours = [(0, &fighters[0], units[0]), (1, &fighters[1], units[1])];
        assert!(!settle_garrison(
            &mut guard,
            &ours,
            |_| 100_000,
            Branches::Open
        ));
        let left = &guard.units()[0];
        assert_eq!(guard.units().len(), 1);
        assert_eq!(left.rank.level, 1);
        assert_eq!(left.rank.experience, experience::needed(left.kind, 1) - 1);
    }

    #[test]
    fn who_won_a_battle_out_of_sight() {
        assert_eq!(winner(Some(Outcome::Victory)), Some(Winner::Defender));
        assert_eq!(winner(Some(Outcome::Defeat)), Some(Winner::Attacker));
        assert_eq!(winner(Some(Outcome::Retreat)), Some(Winner::Attacker));
        assert_eq!(winner(None), None);
    }

    #[test]
    fn the_rival_attacks_only_what_it_mostly_beats() {
        let kind = kind_named("stonebound_sentinel").unwrap();
        let at = |side: Side, cell: &str| {
            Fighter::of(kind, 1, side, Cell::parse(cell).unwrap(), kind.health)
        };
        // Three against one, either way round.
        let many = vec![
            at(Side::Player, "front middle"),
            at(Side::Enemy, "front top"),
            at(Side::Enemy, "front middle"),
            at(Side::Enemy, "front bottom"),
        ];
        let hold = [Retreating::Never, Retreating::Freely];
        assert!(wins_most(&many, hold));
        let few = vec![
            at(Side::Player, "front top"),
            at(Side::Player, "front middle"),
            at(Side::Player, "front bottom"),
            at(Side::Enemy, "front middle"),
        ];
        assert!(!wins_most(&few, hold));
        // Nobody to fight: nothing to lose.
        assert!(wins_most(&[at(Side::Enemy, "front middle")], hold));
        assert_eq!(kind.reach, Reach::Melee, "the sentinel fights hand to hand");
    }
}
