use super::*;
use crate::game::world::experience;
use crate::game::world::squad::Cell;

/// One that never misses, strikes for 20 and has 100 health.
fn fighter(side: Side, cell: &str, reach: Reach) -> Fighter {
    Fighter {
        side,
        leads: false,
        cell: Cell::parse(cell).unwrap(),
        large: false,
        health: 100,
        max_health: 100,
        damage: [20, 20],
        accuracy: 100,
        source: Source::Weapon,
        initiative: 50,
        reach,
        twice: false,
        drain: None,
        armor: 0,
        wards: Vec::new(),
        defending: false,
        worth: 40,
        gold: 30,
        affliction: None,
        aid: None,
        poisoned: None,
        frostbitten: None,
        blistered: None,
        paralyzed: 0,
        petrified: 0,
        rallied: None,
        weakened: None,
        slowed: None,
        shattered: 0,
        warded: None,
        retreating: None,
        fled: false,
        revived: false,
        supplies: Vec::new(),
    }
}

fn ours(cell: &str) -> Fighter {
    fighter(Side::Player, cell, Reach::Melee)
}

fn foe(cell: &str) -> Fighter {
    fighter(Side::Enemy, cell, Reach::Melee)
}

/// A battle in which they act in the order given: their initiatives are too far apart for
/// luck to change it.
fn in_order(mut fighters: Vec<Fighter>) -> Battle {
    let count = fighters.len() as u32;
    for (at, fighter) in fighters.iter_mut().enumerate() {
        fighter.initiative = 10 + 30 * (count - at as u32);
    }
    Battle::new(fighters, 4)
}

fn ill(kind: Ill, power: u32, turns: u32) -> Affliction {
    Affliction {
        kind,
        power,
        turns: [turns, turns],
        chance: 100,
    }
}

fn lasting(amount: u32, turns: u32) -> Lasting {
    Lasting { amount, turns }
}

fn damage(strike: Option<Strike>) -> u32 {
    strike.unwrap().hits[0].damage
}

// Order.

#[test]
fn the_quickest_acts_first_and_everyone_acts_once_a_round() {
    let mut battle = in_order(vec![ours("front top"), foe("front top"), ours("back top")]);
    for round in 1..4 {
        for index in 0..3 {
            assert_eq!((battle.current(), battle.round()), (index, round));
            assert!(battle.defend());
        }
    }
}

#[test]
fn luck_reorders_close_initiatives_from_round_to_round() {
    let mut battle = Battle::new(vec![ours("front top"), foe("front top")], 11);
    let mut firsts = Vec::new();
    for _ in 0..40 {
        firsts.push(battle.current());
        battle.defend();
        battle.defend();
    }
    assert!(firsts.contains(&0) && firsts.contains(&1), "{firsts:?}");
    // Ten apart, luck is never enough.
    let (mut quick, slow) = (foe("front top"), ours("front top"));
    quick.initiative += LUCK;
    let mut battle = Battle::new(vec![slow, quick], 11);
    for _ in 0..40 {
        assert_eq!(battle.current(), 1);
        battle.defend();
        battle.defend();
    }
}

#[test]
fn those_who_wait_act_after_everyone_in_the_order_they_waited() {
    let mut battle = in_order(vec![
        ours("front top"),
        ours("front middle"),
        foe("front top"),
    ]);
    assert!(battle.wait());
    assert!(battle.wait());
    assert_eq!(battle.current(), 2);
    assert!(battle.can_wait(), "the two that waited are still to act");
    assert!(battle.defend());
    assert_eq!((battle.current(), battle.round()), (0, 1));
    assert!(!battle.can_wait() && !battle.wait(), "once a round");
    assert!(battle.defend());
    assert_eq!(battle.current(), 1);
    assert!(battle.defend());
    assert_eq!((battle.current(), battle.round()), (0, 2));
    // The last of a round has nobody to wait for.
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    assert!(battle.defend());
    assert!(!battle.can_wait());
}

#[test]
fn one_that_strikes_twice_has_a_second_turn_for_that_only() {
    let mut quick = ours("front top");
    quick.twice = true;
    quick.supplies = vec![Effect::Fire(5)];
    quick.aid = Some(Aid::Heal(10));
    quick.health = 50;
    let mut battle = in_order(vec![quick, foe("front top"), foe("back top")]);
    assert!(battle.attack(1).is_some());
    assert_eq!(battle.current(), 0);
    assert!(!battle.can_wait() && !battle.can_retreat());
    assert!(battle.supplied(0, 0).is_empty() && battle.aided(0).is_empty());
    assert!(battle.attack(1).is_some());
    assert_eq!(battle.current(), 1, "only the two");
    assert_eq!(battle.fighters()[1].health, 60);
}

#[test]
fn a_slowed_one_acts_later_for_as_many_rounds() {
    let mut frost = foe("front top");
    frost.affliction = Some(ill(Ill::Slow, 50, 1));
    let mut battle = Battle::new(vec![ours("front top"), frost], 4);
    battle.fighters[0].initiative = 80;
    battle.fighters[1].initiative = 60;
    battle.queue = VecDeque::new();
    battle.start_round();
    battle.advance();
    assert!(battle.defend());
    assert!(battle.attack(0).is_some());
    // 40 and luck against 60 and luck.
    assert_eq!(battle.current(), 1);
    battle.defend();
    battle.defend();
    assert_eq!(battle.current(), 0, "for one round");
}

// Reach.

#[test]
fn melee_reaches_the_nearest_line_its_lane_and_those_beside() {
    let mut battle = in_order(vec![
        ours("front top"),
        ours("back middle"),
        foe("front top"),
        foe("front middle"),
        foe("front bottom"),
        foe("back top"),
    ]);
    assert_eq!(
        battle.targets(0),
        [2, 3],
        "not the far lane, nor the back line"
    );
    assert!(battle.targets(1).is_empty(), "its own front line stands");
    // With nobody near, whoever stands in that line.
    battle.fighters[2].health = 0;
    battle.fighters[3].fled = true;
    assert_eq!(battle.targets(0), [4]);
    battle.fighters[4].health = 0;
    assert_eq!(battle.targets(0), [5], "the back line is the nearest now");
    battle.fighters[0].fled = true;
    assert_eq!(battle.targets(1), [5], "the back line steps up");
}

#[test]
fn ranged_reaches_anyone_and_magic_strikes_the_whole_squad() {
    let mut battle = in_order(vec![
        fighter(Side::Player, "back middle", Reach::Magic),
        fighter(Side::Player, "back top", Reach::Ranged),
        foe("front bottom"),
        foe("back middle"),
    ]);
    assert_eq!(battle.targets(1), [2, 3]);
    let strike = battle.attack(3).unwrap();
    let struck: Vec<usize> = strike.hits.iter().map(|hit| hit.target).collect();
    assert_eq!((strike.attacker, struck), (0, vec![2, 3]));
    assert_eq!(battle.fighters()[2].health, 80);
    assert_eq!(battle.fighters()[3].health, 80);
}

#[test]
fn an_attack_out_of_reach_or_on_a_friend_is_refused() {
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    assert_eq!(battle.attack(0), None);
    assert_eq!(battle.attack(5), None);
    assert_eq!(battle.current(), 0, "the turn has not passed");
    assert!(battle.attack(1).is_some());
    assert_eq!(battle.current(), 1);
}

// Blows.

#[test]
fn a_blow_lands_when_the_mean_of_two_draws_is_no_higher_than_its_accuracy() {
    let chance = |accuracy| {
        let mut one = ours("front top");
        one.accuracy = accuracy;
        one.hit_chance()
    };
    assert_eq!([0, 50, 70, 80, 100].map(chance), [0, 52, 83, 93, 100]);
    let share = |accuracy: u32| {
        let (mut me, mut target) = (ours("front top"), foe("front top"));
        me.accuracy = accuracy;
        target.health = 1_000_000;
        target.max_health = 1_000_000;
        let mut battle = in_order(vec![me, target]);
        let blows = 4000;
        let landed = (0..blows)
            .filter(|_| {
                let hit = battle.attack(1).unwrap().hits[0];
                assert_eq!(hit.landing == Landing::Struck, hit.damage > 0);
                battle.defend();
                hit.landing == Landing::Struck
            })
            .count();
        100 * landed / blows
    };
    assert_eq!(share(100), 100);
    assert_eq!(share(0), 0);
    assert!((91..=95).contains(&share(80)), "{}", share(80));
    assert!((48..=54).contains(&share(50)), "{}", share(50));
}

#[test]
fn a_hero_that_strikes_a_whole_squad_is_less_sure_of_each_further_one() {
    let mut hero = fighter(Side::Player, "back top", Reach::Magic);
    hero.accuracy = 10;
    let squad = ["front top", "front middle", "front bottom"];
    let landed = |leads: bool| {
        (0..400)
            .map(|seed| {
                let mut hero = hero.clone();
                hero.leads = leads;
                hero.initiative = 90;
                let fighters = std::iter::once(hero).chain(squad.map(foe)).collect();
                let strike = Battle::new(fighters, seed).attack(1).unwrap();
                let hits = strike.hits.iter();
                hits.filter(|hit| hit.landing == Landing::Struck).count()
            })
            .sum::<usize>()
    };
    assert!(landed(true) < landed(false) / 2 + 10);
}

#[test]
fn damage_covers_its_range_and_repeats_with_the_seed() {
    let blows = |seed| {
        let (mut me, mut target) = (ours("front top"), foe("front top"));
        me.damage = [18, 28];
        me.initiative = 90;
        target.health = 100_000;
        let mut battle = Battle::new(vec![me, target], seed);
        (0..200)
            .map(|_| {
                let blow = damage(battle.attack(1));
                battle.defend();
                blow
            })
            .collect::<Vec<u32>>()
    };
    // (The target defends from its first turn on: half of 18 to 28.)
    let drawn = blows(42);
    assert_eq!(drawn, blows(42));
    assert_ne!(drawn, blows(43));
    let after = &drawn[1..];
    assert_eq!(
        (after.iter().min(), after.iter().max()),
        (Some(&9), Some(&14))
    );
}

#[test]
fn armor_takes_its_share_and_defending_half_of_what_is_left() {
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    battle.fighters[1].armor = 20;
    assert_eq!(damage(battle.attack(1)), 16);
    assert!(battle.defend());
    // 20 and half of the other 80: 60 in 100.
    assert_eq!(battle.fighters()[1].guard(), 60);
    let strike = battle.attack(1).unwrap();
    assert!(strike.hits[0].defended);
    assert_eq!(strike.hits[0].damage, 8);
    assert_eq!(battle.current(), 1);
    assert_eq!(battle.fighters()[1].guard(), 20, "until its next turn");
    // However much there is, a tenth gets through, and at least 1.
    battle.fighters[1].armor = 200;
    assert_eq!(battle.fighters()[1].guard(), MOST_ARMOR);
    assert_eq!(battle.fighters()[1].takes(100), 10);
    assert_eq!(battle.fighters()[1].takes(5), 1);
    assert_eq!(battle.fighters()[1].takes(0), 0);
}

#[test]
fn wards_hold_attacks_off_once_or_always() {
    let mut burning = ours("front top");
    burning.source = Source::Fire;
    burning.affliction = Some(ill(Ill::Poison, 5, 2));
    let mut battle = in_order(vec![burning, foe("front top")]);
    let ward = |against, once| Ward {
        against,
        once,
        from: None,
    };
    battle.fighters[1].wards = vec![
        ward(Threat::Of(Source::Fire), true),
        ward(Threat::An(Ill::Poison), false),
    ];
    let hit = battle.attack(1).unwrap().hits[0];
    assert_eq!(
        (hit.landing, hit.damage, hit.affliction),
        (Landing::Warded, 0, None)
    );
    battle.defend();
    // The first is used up; the second holds the poison off every time.
    for _ in 0..3 {
        let hit = battle.attack(1).unwrap().hits[0];
        assert_eq!((hit.landing, hit.affliction), (Landing::Struck, None));
        battle.defend();
    }
    battle.fighters[1].wards = vec![ward(Threat::Of(Source::Fire), false)];
    for _ in 0..3 {
        assert_eq!(battle.attack(1).unwrap().hits[0].landing, Landing::Warded);
        battle.defend();
    }
}

#[test]
fn a_draining_blow_gives_health_and_the_rest_to_the_wounded() {
    let mut vampire = ours("front top");
    vampire.damage = [60, 60];
    vampire.drain = Some(Drain {
        percent: 50,
        shared: true,
    });
    vampire.health = 90;
    let mut battle = in_order(vec![
        vampire,
        foe("front top"),
        ours("back top"),
        ours("back middle"),
        ours("back bottom"),
    ]);
    battle.fighters[2].health = 95;
    battle.fighters[3].health = 50;
    // 30: 10 to itself, then 10 each to the two wounded, who has no room passes it on.
    let strike = battle.attack(1).unwrap();
    assert_eq!(strike.drained, [(0, 10), (2, 5), (3, 15)]);
    // Of the health it really took: 40 were left.
    battle.fighters[1].health = 40;
    battle.fighters[0].health = 10;
    battle.fighters[0].drain = Some(Drain {
        percent: 50,
        shared: false,
    });
    battle.current = Turn {
        fighter: 0,
        kind: TurnKind::Own,
    };
    assert_eq!(battle.attack(1).unwrap().drained, [(0, 20)]);
}

// What lasts.

#[test]
fn poison_takes_health_as_each_of_the_next_turns_begins() {
    let mut dancer = ours("front top");
    dancer.affliction = Some(ill(Ill::Poison, 6, 3));
    let mut battle = in_order(vec![dancer, foe("front top"), foe("front middle")]);
    let strike = battle.attack(1).unwrap();
    assert_eq!(strike.hits[0].affliction, Some(ill(Ill::Poison, 6, 3)));
    let tick = Tick::Eaten {
        fighter: 1,
        ill: Ill::Poison,
        damage: 6,
        fatal: false,
    };
    assert_eq!(battle.take_ticks(), [tick]);
    assert_eq!(battle.fighters()[1].health, 100 - 20 - 6);
    // Its turn back from a wait does not count.
    assert!(battle.wait() && battle.defend());
    assert_eq!(battle.current(), 1);
    assert!(battle.take_ticks().is_empty());
    // Two more of its turns, then it is gone.
    for _ in 0..10 {
        assert!(battle.defend());
    }
    assert_eq!(battle.fighters()[1].health, 100 - 20 - 3 * 6);
    assert_eq!(battle.fighters()[1].poisoned, None);
}

#[test]
fn what_eats_adds_up_and_of_a_kind_the_stronger_stays() {
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    battle.fighters[1].poisoned = Some(lasting(5, 2));
    battle.fighters[1].frostbitten = Some(lasting(7, 1));
    battle.fighters[1].blistered = Some(lasting(3, 2));
    battle.defend();
    assert_eq!(battle.fighters()[1].health, 100 - 15);
    assert_eq!(battle.take_ticks().len(), 3);
    let target = &battle.fighters()[1];
    assert_eq!(target.frostbitten, None);
    assert!(!target.may_suffer(&ill(Ill::Poison, 4, 3)));
    assert!(target.may_suffer(&ill(Ill::Poison, 5, 3)));
    assert!(target.may_suffer(&ill(Ill::Frostbite, 1, 3)));
}

#[test]
fn poison_may_fell_the_last_foe_and_end_the_battle() {
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    battle.fighters[1].poisoned = Some(lasting(6, 3));
    battle.fighters[1].health = 5;
    battle.defend();
    assert_eq!(battle.outcome(), Some(Outcome::Victory));
    let ticks = battle.take_ticks();
    assert!(matches!(
        ticks[..],
        [Tick::Eaten {
            damage: 5,
            fatal: true,
            ..
        }]
    ));
}

#[test]
fn a_held_fighter_loses_its_next_turns_and_is_not_held_again() {
    let mut sentinel = ours("front top");
    sentinel.affliction = Some(ill(Ill::Paralysis, 0, 2));
    let mut battle = in_order(vec![sentinel, foe("front top"), foe("front middle")]);
    assert!(battle.attack(1).unwrap().hits[0].affliction.is_some());
    assert_eq!(battle.current(), 2);
    assert_eq!(battle.take_ticks(), [Tick::Held(1)]);
    battle.defend();
    assert_eq!(battle.attack(1).unwrap().hits[0].affliction, None);
    assert_eq!(battle.take_ticks(), [Tick::Held(1)], "the second of two");
    battle.defend();
    battle.defend();
    assert_eq!(battle.current(), 1);
}

#[test]
fn nothing_takes_hold_without_luck_or_of_the_fallen() {
    let mut sentinel = ours("front top");
    sentinel.affliction = Some(Affliction {
        chance: 0,
        ..ill(Ill::Paralysis, 0, 1)
    });
    let mut battle = in_order(vec![sentinel, foe("front top"), foe("front middle")]);
    assert_eq!(battle.attack(1).unwrap().hits[0].affliction, None);
    battle.defend();
    battle.defend();
    battle.fighters[0].affliction = Some(ill(Ill::Paralysis, 0, 1));
    battle.fighters[1].health = 10;
    let hit = battle.attack(1).unwrap().hits[0];
    assert!(hit.fatal && hit.affliction.is_none());
}

#[test]
fn how_long_it_lasts_is_drawn() {
    let mut dancer = ours("front top");
    dancer.initiative = 90;
    dancer.affliction = Some(Affliction {
        turns: [2, 4],
        ..ill(Ill::Blister, 6, 1)
    });
    let mut drawn: Vec<u32> = (0..60)
        .map(|seed| {
            let mut battle = Battle::new(vec![dancer.clone(), foe("front top")], seed);
            battle.attack(1);
            // (One turn has begun already.)
            battle.fighters()[1].blistered.unwrap().turns + 1
        })
        .collect();
    drawn.sort_unstable();
    drawn.dedup();
    assert_eq!(drawn, [2, 3, 4]);
}

#[test]
fn weaker_blows_and_broken_armor() {
    let mut witch = ours("front top");
    witch.affliction = Some(ill(Ill::Weaken, 50, 1));
    let mut battle = in_order(vec![witch, foe("front top")]);
    battle.attack(1);
    assert_eq!(damage(battle.attack(0)), 10);
    assert_eq!(battle.fighters()[1].weakened, None, "one turn");
    battle.fighters[1].armor = 30;
    battle.fighters[0].affliction = Some(ill(Ill::Shatter, 20, 1));
    assert_eq!(damage(battle.attack(1)), 14);
    assert_eq!(battle.fighters()[1].guard(), 10);
    battle.defend();
    // Never more than there was.
    battle.attack(1);
    assert_eq!(battle.fighters()[1].shattered, 30);
}

#[test]
fn one_whose_blows_only_afflict_strikes_whom_it_can_take_hold_of() {
    let mut medusa = ours("front top");
    medusa.damage = [0, 0];
    medusa.affliction = Some(ill(Ill::Petrify, 0, 2));
    let mut battle = in_order(vec![medusa, foe("front top"), foe("front middle")]);
    let hit = battle.attack(1).unwrap().hits[0];
    assert_eq!((hit.landing, hit.damage), (Landing::Struck, 0));
    assert_eq!(hit.affliction.map(|ill| ill.kind), Some(Ill::Petrify));
    assert_eq!(battle.fighters()[1].health, 100);
    battle.defend();
    assert_eq!(battle.targets(0), [2]);
}

// Leaving the field.

#[test]
fn a_fighter_leaves_as_its_next_turn_comes_and_lives() {
    let mut battle = in_order(vec![
        ours("front top"),
        foe("front top"),
        ours("front middle"),
    ]);
    assert!(battle.retreat());
    assert!(battle.fighters()[0].is_standing(), "still in reach");
    assert_eq!(battle.targets(1), [0, 2]);
    assert!(battle.attack(0).is_some());
    assert!(battle.defend());
    assert_eq!(battle.take_ticks(), [Tick::Fled(0)]);
    assert_eq!((battle.current(), battle.round()), (1, 2));
    assert!(battle.fighters()[0].is_alive() && !battle.fighters()[0].is_standing());
    assert_eq!(battle.targets(1), [2]);
    assert_eq!(battle.outcome(), None);
    battle.defend();
    assert!(battle.retreat());
    battle.defend();
    assert_eq!(battle.outcome(), Some(Outcome::Retreat));
}

#[test]
fn one_that_waited_first_leaves_a_turn_later() {
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    assert!(battle.wait() && battle.defend());
    assert!(battle.retreat());
    assert_eq!(battle.take_ticks(), [Tick::Retreats(0)]);
    battle.defend();
    assert_eq!(battle.take_ticks(), [Tick::Fled(0)]);
}

#[test]
fn one_on_its_way_out_does_not_set_out_again() {
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    assert!(battle.can_retreat());
    // As a turn it is urged to finds it.
    battle.fighters[0].retreating = Some(1);
    assert!(!battle.can_retreat() && !battle.retreat());
}

#[test]
fn nobody_leaves_walls_and_fear_holds_them() {
    let mut dread = ours("front top");
    dread.affliction = Some(ill(Ill::Fear, 0, 1));
    let squad = || vec![dread.clone(), foe("front top"), foe("front middle")];
    let mut battle = in_order(squad());
    battle.set_retreating(Side::Enemy, Retreating::Never);
    let took = battle.attack(1).unwrap().hits[0].affliction.unwrap();
    assert_eq!(took.kind, Ill::Paralysis);
    assert_eq!(battle.take_ticks(), [Tick::Held(1)]);
    assert!(!battle.can_retreat() && !battle.retreat());
    // Neutrals only leave when they are scared off.
    let mut battle = in_order(squad());
    battle.set_retreating(Side::Enemy, Retreating::Unwilling);
    battle.attack(1);
    assert_eq!(battle.take_ticks(), [Tick::Fled(1)]);
}

// Helping.

#[test]
fn a_healer_heals_a_wounded_fighter_of_its_side() {
    let mut paladin = ours("front top");
    paladin.aid = Some(Aid::Heal(30));
    let mut battle = in_order(vec![paladin, ours("front middle"), foe("front top")]);
    assert!(battle.aided(0).is_empty(), "no one is wounded");
    battle.fighters[1].health = 90;
    battle.fighters[2].health = 40;
    assert_eq!(battle.aided(0), [1]);
    assert_eq!(battle.aid(2), None, "not a foe");
    assert_eq!(
        battle.aid(1).unwrap().helped,
        [(1, 10)],
        "never above whole"
    );
    assert_eq!(battle.current(), 1, "the turn has passed");
    assert!(battle.aided(1).is_empty(), "only a healer heals");
}

#[test]
fn the_other_aids() {
    let with = |aid| {
        let mut helper = ours("back top");
        helper.aid = Some(aid);
        let mut battle = in_order(vec![helper, foe("front top"), ours("front top")]);
        battle.fighters[2].health = 40;
        battle.fighters[2].poisoned = Some(lasting(5, 3));
        battle
    };
    let mut battle = with(Aid::HealAll(20));
    battle.fighters[0].health = 95;
    assert_eq!(battle.aid(2).unwrap().helped, [(0, 5), (2, 20)]);

    let mut battle = with(Aid::Cure);
    assert_eq!(battle.aided(0), [2]);
    assert!(battle.aid(2).is_some());
    assert_eq!(battle.fighters()[2].curable(), 0);

    // Once a battle, with a share of the whole health.
    let mut battle = with(Aid::Revive(50));
    assert!(battle.aided(0).is_empty());
    battle.fighters[2].health = 0;
    assert_eq!(battle.aid(2).unwrap().helped, [(2, 50)]);
    battle.fighters[2].health = 0;
    assert!(battle.aided(0).is_empty());

    // An urged one acts at once, and once more in its own turn.
    let mut battle = with(Aid::Urge);
    assert_eq!(battle.aided(0), [2], "not itself");
    assert!(battle.aid(2).is_some());
    assert_eq!(battle.current(), 2);
    assert!(
        battle.take_ticks().is_empty(),
        "poison waits for its own turn"
    );
    assert!(battle.attack(1).is_some());
    assert!(battle.defend());
    assert_eq!(battle.current(), 2);

    // A ward ends as its giver's next turn begins.
    let fire = Threat::Of(Source::Fire);
    let mut battle = with(Aid::Protect(fire));
    battle.fighters[1].source = Source::Fire;
    assert!(battle.aid(2).is_some());
    assert_eq!(battle.attack(2).unwrap().hits[0].landing, Landing::Warded);
    assert!(battle.defend());
    assert_eq!(battle.current(), 0);
    assert_eq!(battle.fighters()[2].ward_against(&[fire]), None);
}

#[test]
fn a_war_cry_strengthens_the_whole_side_for_its_next_turns() {
    let mut warlord = foe("front top");
    warlord.aid = Some(Aid::WarCry {
        percent: 25,
        turns: 2,
    });
    let mut battle = in_order(vec![warlord, foe("front middle"), ours("front top")]);
    for fighter in &mut battle.fighters {
        fighter.health = 1000;
        fighter.max_health = 1000;
    }
    assert_eq!(battle.aid(1).unwrap().helped, [(0, 0), (1, 0)]);
    assert_eq!(battle.fighters()[0].rallied, Some(lasting(25, 2)));
    // Two turns of blows a quarter harder, then plain ones.
    let mut blows = Vec::new();
    for _ in 0..8 {
        let target = if battle.turn() == Side::Enemy { 2 } else { 0 };
        blows.push(damage(battle.attack(target)));
    }
    assert_eq!(blows, [25, 20, 25, 25, 20, 25, 20, 20]);
}

#[test]
fn the_winners_healers_have_a_last_turn() {
    let mut paladin = ours("back top");
    paladin.aid = Some(Aid::Heal(30));
    let mut battle = in_order(vec![ours("front top"), foe("front top"), paladin]);
    battle.fighters[0].health = 40;
    battle.fighters[0].poisoned = Some(lasting(5, 3));
    battle.fighters[1].health = 10;
    assert!(battle.attack(1).unwrap().hits[0].fatal);
    assert!(battle.is_mending() && battle.outcome().is_none());
    assert_eq!(battle.current(), 2);
    assert_eq!(battle.fighters()[0].poisoned, None);
    assert!(!battle.can_wait() && !battle.can_retreat());
    assert_eq!(battle.choose(), Order::Aid(0));
    assert!(battle.aid(0).is_some());
    assert_eq!(battle.outcome(), Some(Outcome::Victory));
    assert_eq!(battle.fighters()[0].health, 70);
}

// The end, and what it brings.

#[test]
fn the_battle_ends_when_a_side_has_no_one_on_the_field() {
    let mut battle = in_order(vec![ours("front top"), foe("front top")]);
    battle.fighters[1].health = 5;
    assert!(battle.attack(1).unwrap().hits[0].fatal);
    assert_eq!(battle.outcome(), Some(Outcome::Victory));
    assert_eq!(battle.attack(1), None);
    assert!(!battle.defend() && !battle.wait() && !battle.retreat());

    let mut battle = in_order(vec![foe("front top"), ours("front top")]);
    battle.fighters[1].health = 5;
    battle.attack(1);
    assert_eq!(battle.outcome(), Some(Outcome::Defeat));

    // A squad already down loses at once.
    let mut fallen = foe("front top");
    fallen.health = 0;
    let battle = Battle::new(vec![ours("front top"), fallen], 1);
    assert_eq!(battle.outcome(), Some(Outcome::Victory));
}

#[test]
fn foes_on_the_field_share_the_worth_of_each_that_falls() {
    let mut battle = in_order(vec![
        fighter(Side::Player, "front top", Reach::Ranged),
        ours("front middle"),
        foe("front top"),
        foe("front middle"),
    ]);
    battle.fighters[2].worth = 71;
    battle.fighters[3].worth = 30;
    battle.fighters[3].gold = 25;
    battle.fighters[2].health = 1;
    battle.fighters[3].health = 1;
    assert_eq!(battle.spoils().experience, [1, 1, 1, 1], "at least 1");
    // One falls to both, the next once the other of ours has left.
    battle.attack(2);
    assert_eq!(battle.spoils().experience, [35, 35, 0, 1]);
    battle.fighters[1].fled = true;
    battle.fighters[1].damage = [0, 0];
    battle.defend();
    battle.defend();
    battle.attack(3);
    assert_eq!(battle.outcome(), Some(Outcome::Victory));
    let boons = Boons {
        experience: 20,
        gold: 20,
    };
    battle.set_boons(Side::Player, boons);
    let spoils = battle.spoils();
    // 65 and 35, a fifth more; 55 gold, a fifth more.
    assert_eq!(spoils.experience, [78, 42, 0, 0]);
    assert_eq!(spoils.gold, 66);
    assert_eq!(spoils.experience_of(9), 0);
    // No gold for one that got away, nor from a battle not won.
    battle.fighters[3].health = 1;
    assert_eq!(battle.spoils().gold, 36);
    battle.outcome = Some(Outcome::Retreat);
    assert_eq!(battle.spoils().gold, 0);
}

#[test]
fn a_battle_out_of_sight_is_fought_to_its_end() {
    // Three against one: the three win, and the same seed fights the same way.
    let squads = || {
        vec![
            ours("front middle"),
            foe("front top"),
            foe("front middle"),
            foe("front bottom"),
        ]
    };
    let fought = |fighters: Vec<Fighter>| {
        let mut battle = Battle::new(fighters, 11);
        let used = battle.play_out();
        (battle, used)
    };
    let (mut battle, used) = fought(squads());
    assert!(used.is_empty(), "nobody has supplies");
    assert_eq!(battle.outcome(), Some(Outcome::Defeat));
    assert!(battle.take_ticks().is_empty());
    let health =
        |battle: &Battle| -> Vec<u32> { battle.fighters().iter().map(|one| one.health).collect() };
    assert_eq!(health(&battle), health(&fought(squads()).0));
    // Neither can harm the other: the attackers give up in the end.
    let mut hopeless = vec![ours("front top"), foe("front top")];
    for fighter in &mut hopeless {
        fighter.accuracy = 0;
    }
    let (battle, _) = fought(hopeless.clone());
    assert_eq!(battle.outcome(), Some(Outcome::Victory));
    assert!(battle.fighters()[1].fled && battle.round() == GIVE_UP_ROUND + 2);
    // If they cannot leave either, it is called off.
    let mut battle = Battle::new(hopeless, 11);
    battle.set_retreating(Side::Enemy, Retreating::Never);
    battle.play_out();
    assert_eq!((battle.outcome(), battle.round()), (None, LAST_ROUND + 1));
}

// Supplies.

#[test]
fn a_hero_uses_up_potions_on_its_own_side() {
    let mut hero = ours("front top");
    hero.supplies = vec![
        Effect::Heal(50),
        Effect::Cleanse,
        Effect::Might(lasting(25, 2)),
        Effect::Ward(lasting(50, 2)),
    ];
    let mut battle = in_order(vec![hero, ours("front middle"), foe("front top")]);
    battle.fighters[1].health = 30;
    battle.fighters[1].poisoned = Some(lasting(5, 2));
    // Healing reaches the wounded of its side, cleansing the ill, the rest all of its
    // side; no one is reached by what it does not carry.
    assert_eq!(battle.supplied(0, 0), [1]);
    assert_eq!(battle.supplied(0, 1), [1]);
    assert_eq!(battle.supplied(0, 2), [0, 1]);
    assert!(battle.supplied(0, 9).is_empty() && battle.supplied(1, 0).is_empty());
    assert_eq!(battle.use_supply(0, 2), None, "not on a foe");
    let usage = battle.use_supply(0, 1).unwrap();
    assert_eq!((usage.helped, usage.hits.len()), (Some((1, 50)), 0));
    assert_eq!(battle.fighters()[0].supplies.len(), 3, "used up");
    assert_eq!(battle.current(), 1, "the turn has passed");
    assert_eq!(battle.fighters()[1].health, 75, "poison takes its due");
    battle.defend();
    battle.defend();
    assert_eq!(battle.use_supply(0, 1).unwrap().helped, Some((1, 0)));
    assert_eq!(battle.fighters()[1].health, 75, "cured");
    battle.defend();
    battle.defend();
    // A ward halves blows for its drinker's next two turns; might makes its own harder.
    battle.use_supply(1, 0).unwrap();
    battle.defend();
    assert_eq!(damage(battle.attack(0)), 10);
    battle.use_supply(0, 0).unwrap();
    battle.defend();
    assert_eq!(damage(battle.attack(0)), 10);
    assert_eq!(damage(battle.attack(2)), 25);
    assert_eq!(battle.fighters()[0].warded, None);
}

#[test]
fn a_hero_reads_scrolls_on_enemies_out_of_its_reach() {
    let mut hero = ours("back middle");
    hero.supplies = vec![Effect::Fire(45), Effect::Storm(25), Effect::Bind];
    let mut battle = in_order(vec![
        hero,
        ours("front middle"),
        foe("front middle"),
        foe("back top"),
    ]);
    battle.fighters[3].armor = 20;
    assert!(battle.targets(0).is_empty(), "its front line shields it");
    assert_eq!(battle.supplied(0, 0), [2, 3]);
    assert_eq!(battle.use_supply(0, 1), None, "not on its own side");
    let fire = battle.use_supply(0, 3).unwrap().hits[0];
    assert_eq!((fire.target, fire.damage, fire.defended), (3, 36, false));
    for _ in 0..3 {
        battle.defend();
    }
    let storm = battle.use_supply(0, 2).unwrap().hits;
    let hits: Vec<(usize, u32)> = storm.iter().map(|hit| (hit.target, hit.damage)).collect();
    assert_eq!(hits, [(2, 13), (3, 10)], "both defended");
    for _ in 0..3 {
        battle.defend();
    }
    // A binding does no damage, and its target loses its next turn.
    let bound = battle.use_supply(0, 2).unwrap().hits[0];
    assert_eq!(bound.damage, 0);
    assert_eq!(bound.affliction.map(|ill| ill.kind), Some(Ill::Paralysis));
    battle.defend();
    assert_eq!(
        (battle.current(), battle.take_ticks()),
        (3, vec![Tick::Held(2)])
    );
}

// Choosing.

#[test]
fn a_fighter_strikes_whom_it_fells_then_the_weakest_and_spares_the_defending() {
    let mut battle = in_order(vec![
        fighter(Side::Enemy, "front middle", Reach::Ranged),
        ours("front top"),
        ours("back top"),
        ours("back middle"),
    ]);
    battle.fighters[1].health = 60;
    battle.fighters[2].health = 40;
    assert_eq!(battle.choose(), Order::Attack(2));
    battle.fighters[2].defending = true;
    assert_eq!(battle.choose(), Order::Attack(1));
    battle.fighters[3].health = 20;
    assert_eq!(battle.choose(), Order::Attack(3));
    // One it cannot harm, or a ward to be spent, is no target worth it.
    battle.fighters[3].wards = vec![Ward {
        against: Threat::Of(Source::Weapon),
        once: false,
        from: None,
    }];
    assert_eq!(battle.choose(), Order::Attack(1));
    // Behind its own line there is nobody to strike.
    let shielded = in_order(vec![
        foe("back middle"),
        foe("front middle"),
        ours("front top"),
    ]);
    assert_eq!(shielded.choose(), Order::Defend);
}

#[test]
fn a_healer_that_strikes_too_heals_at_half_health_and_strikes_to_fell() {
    let mut paladin = foe("front top");
    paladin.aid = Some(Aid::Heal(30));
    let mut battle = in_order(vec![paladin, ours("front top"), foe("front middle")]);
    battle.fighters[2].health = 60;
    assert_eq!(battle.choose(), Order::Attack(1));
    battle.fighters[2].health = 50;
    assert_eq!(battle.choose(), Order::Aid(2));
    battle.fighters[1].health = 20;
    assert_eq!(battle.choose(), Order::Attack(1));
}

#[test]
fn a_leader_leaves_a_lost_battle_while_someone_covers_it() {
    let mut leader = foe("back top");
    leader.leads = true;
    let mut squads = vec![leader, foe("front middle")];
    squads.extend(["front top", "front middle", "front bottom"].map(ours));
    for strong in &mut squads[2..] {
        strong.health = 400;
        strong.max_health = 400;
        strong.damage = [40, 40];
    }
    let mut battle = in_order(squads);
    assert_eq!(battle.choose(), Order::Retreat);
    // Neutrals never do, nor does a leader left alone, nor anyone in a fair fight.
    battle.set_retreating(Side::Enemy, Retreating::Unwilling);
    assert_ne!(battle.choose(), Order::Retreat);
    battle.set_retreating(Side::Enemy, Retreating::Freely);
    battle.fighters[1].health = 0;
    assert_ne!(battle.choose(), Order::Retreat);
    battle.fighters[1].health = 100;
    for even in &mut battle.fighters[2..] {
        even.health = 60;
        even.damage = [20, 20];
    }
    assert_ne!(battle.choose(), Order::Retreat);
}

#[test]
fn an_enemy_hero_uses_its_supplies_and_the_players_auto_battle_does_not() {
    let supplies = vec![Effect::Storm(25), Effect::Heal(50), Effect::Bind];
    let uses = |supply, target| Order::Use { supply, target };
    let mut hero = foe("front middle");
    hero.supplies = supplies.clone();
    let mut battle = in_order(vec![hero, ours("front middle"), ours("front top")]);
    // Against a squad no stronger than this it saves its scrolls.
    battle.fighters[1].health = 50;
    battle.fighters[2].health = 50;
    assert_eq!(battle.choose(), Order::Attack(1));
    // One badly hurt is healed first, if that is more than a blow takes.
    battle.fighters[0].health = 40;
    assert_eq!(battle.choose(), uses(1, 0));
    // Outmatched, it binds the hardest one, or strikes with a scroll whom that fells.
    battle.fighters[0].health = 100;
    battle.fighters[1].health = 300;
    battle.fighters[2].health = 300;
    battle.fighters[2].damage = [60, 60];
    assert_eq!(battle.choose(), uses(2, 2));
    battle.fighters[2].health = 25;
    battle.fighters[1].damage = [90, 90];
    assert_eq!(battle.choose(), uses(0, 2));
    // The player's are the player's to use, however wounded.
    let mut hero = ours("front middle");
    hero.supplies = supplies;
    hero.health = 10;
    let battle = in_order(vec![hero, foe("front middle")]);
    assert_eq!(battle.choose(), Order::Attack(1));
}

#[test]
fn it_waits_to_help_whom_the_foe_will_wound() {
    let mut healer = foe("back top");
    healer.damage = [0, 0];
    healer.aid = Some(Aid::Heal(30));
    let mut battle = in_order(vec![healer, ours("front top"), foe("front top")]);
    assert_eq!(battle.choose(), Order::Wait);
    assert!(battle.wait());
    assert!(battle.attack(2).is_some());
    battle.defend();
    assert_eq!(battle.choose(), Order::Aid(2));
}

// Kinds.

#[test]
fn a_fighter_comes_from_its_kind_and_grows_with_its_level() {
    use crate::game::world::figure::{AEGIS_KNIGHT, DRAGON, PALADIN, UNDERDARK_BLADE_DANCER};
    let front = Cell::FRONT_MIDDLE;
    let knight = Fighter::of(&AEGIS_KNIGHT, 1, Side::Player, front, 500);
    assert_eq!(knight.health, AEGIS_KNIGHT.health, "never above whole");
    assert_eq!(
        (knight.damage, knight.worth),
        (AEGIS_KNIGHT.damage, AEGIS_KNIGHT.worth)
    );
    assert_eq!(knight.accuracy, 100, "what its data does not say");
    // A large one stands in the front of its lane.
    let back = Cell::parse("back top").unwrap();
    let dragon = Fighter::of(&DRAGON, 1, Side::Enemy, back, 10);
    assert!(dragon.large);
    assert_eq!(dragon.cell, Cell::parse("front top").unwrap());
    // Levels add to its health, damage, worth, healing and what its ills eat.
    let grown = |value| experience::at_level(value, 3);
    let veteran = Fighter::of(&AEGIS_KNIGHT, 3, Side::Player, front, 500);
    assert_eq!(veteran.max_health, grown(AEGIS_KNIGHT.health));
    assert_eq!(veteran.damage, AEGIS_KNIGHT.damage.map(grown));
    assert_eq!(veteran.worth, grown(AEGIS_KNIGHT.worth));
    let dancer = Fighter::of(&UNDERDARK_BLADE_DANCER, 3, Side::Enemy, front, 100);
    let poison = UNDERDARK_BLADE_DANCER.affliction.unwrap();
    assert_eq!(dancer.affliction.unwrap().power, grown(poison.power));
    let paladin = Fighter::of(&PALADIN, 3, Side::Player, front, 100);
    let Some(Aid::Heal(amount)) = PALADIN.aid else {
        panic!("the paladin heals");
    };
    assert_eq!(paladin.aid, Some(Aid::Heal(grown(amount))));
}
