//! The rival's mind on the map: where each of its heroes goes on its turn (see
//! docs/design.md "Rival").
//!
//! A hero of the rival's sees the whole map. It goes for the nearest goal worth having:
//! a gold mine or mana source, a city or the player's capital, a treasure, a bag of
//! goods or ruins to take, and the figures and garrisons that stand in its way. A goal
//! it has to fight for counts only while it takes its squad to be the stronger (see
//! [`super::clash::stronger`]); the world screen lists the goals and settles that.
//!
//! Of the goals it can reach, it takes the one it reaches in the fewest turns; of those,
//! the worthiest (see the `WORTH_` constants); of those, the nearest in movement points;
//! then the one listed first. It walks as far as this turn's points pay for, and takes
//! or attacks the goal if they reach it, as the player's hero does (see
//! [`super::turns`]).

use std::cmp::Reverse;

use super::map::TerrainMap;
use super::path::{self, Passage, PathMap};
use super::turns;

/// How much having a goal is worth to the rival: only goals equally far apart are told
/// apart by it. The player's capital: taking it wins the game.
pub const WORTH_CAPITAL: u32 = 100;
/// One of the player's heroes.
pub const WORTH_HERO: u32 = 60;
/// A city.
pub const WORTH_CITY: u32 = 50;
/// A gold mine or a mana source.
pub const WORTH_SITE: u32 = 40;
/// Ruins.
pub const WORTH_RUINS: u32 = 30;
/// A treasure or a bag of goods.
pub const WORTH_TREASURE: u32 = 20;
/// A neutral figure, for what it guards and the experience.
pub const WORTH_NEUTRAL: u32 = 10;

/// What reaching a goal does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Errand {
    /// Stepping onto its tile takes it.
    Take,
    /// Its tile is attacked from the one before it, never walked onto.
    Fight,
}

/// Something on the map a hero of the rival's may go for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goal {
    pub tile: (usize, usize),
    pub errand: Errand,
    /// How much it is worth having (see [`WORTH_CAPITAL`] and the rest).
    pub worth: u32,
}

/// Where a hero goes this turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// The goal it goes for, an index into the goals it was given.
    pub goal: usize,
    /// Its way there: where it stands first, the goal's tile last.
    pub tiles: Vec<(usize, usize)>,
    /// How many steps of the way it walks this turn (none when it attacks from where it
    /// stands).
    pub steps: usize,
    /// The movement points it spends: the steps walked, and the attack if it makes one.
    pub cost: u32,
    /// The goal is reached this turn: walked onto and taken, or attacked.
    pub arrives: bool,
}

/// How a goal ranks: the turns to reach it, then its worth (the more the better), then
/// the points to reach it; the least first.
type Rank = (u32, Reverse<u32>, u32);

/// Where a hero of the rival's standing on `from`, with `moves` movement points left and
/// `per_turn` each turn, goes for one of `goals` on `map`, not walking over `taken`
/// tiles (a goal to take must not be taken; a goal to fight is). `None` when no goal can
/// be reached, or not even one step this turn.
pub fn choose(
    map: &TerrainMap,
    from: (usize, usize),
    moves: u32,
    per_turn: u32,
    goals: &[Goal],
    taken: &dyn Fn((usize, usize)) -> bool,
) -> Option<Move> {
    let ways = PathMap::new(map, from, |tile| {
        if taken(tile) {
            Passage::End
        } else {
            Passage::Open
        }
    });
    let mut best: Option<(Rank, Move)> = None;
    for (index, goal) in goals.iter().enumerate() {
        if goal.tile == from || (goal.errand == Errand::Take && taken(goal.tile)) {
            continue;
        }
        let Some(tiles) = ways.to(goal.tile) else {
            continue;
        };
        let costs = path::step_costs(map, &tiles);
        let costs = match goal.errand {
            Errand::Take => costs,
            Errand::Fight => turns::with_attack(costs, moves, per_turn),
        };
        let turns = turns::turns_of_steps(&costs, moves, per_turn);
        let Some(&last) = turns.last() else {
            continue;
        };
        let key = (last, Reverse(goal.worth), costs.iter().sum());
        if best.as_ref().is_some_and(|(best, _)| *best <= key) {
            continue;
        }
        let now = turns.iter().take_while(|&&turn| turn == 0).count();
        let arrives = now == turns.len();
        // The goal's own tile is not walked onto when fought: reaching it is the attack.
        let steps = if arrives && goal.errand == Errand::Fight {
            now - 1
        } else {
            now
        };
        let cost = costs[..now].iter().sum();
        best = Some((
            key,
            Move {
                goal: index,
                tiles,
                steps,
                cost,
                arrives,
            },
        ));
    }
    best.map(|(_, chosen)| chosen)
        .filter(|chosen| chosen.cost > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::world::path::STEP;
    use crate::game::world::turns::{MOVE_POINTS, attack_cost};

    fn open() -> TerrainMap {
        TerrainMap::from_rows(&[
            "....................",
            "....................",
            "....................",
            "....................",
            "....................",
        ])
    }

    fn nothing(_: (usize, usize)) -> bool {
        false
    }

    fn take(tile: (usize, usize), worth: u32) -> Goal {
        Goal {
            tile,
            errand: Errand::Take,
            worth,
        }
    }

    fn fight(tile: (usize, usize), worth: u32) -> Goal {
        Goal {
            tile,
            errand: Errand::Fight,
            worth,
        }
    }

    #[test]
    fn the_nearest_goal_wins_and_is_taken_by_stepping_on_it() {
        let goals = [take((14, 2), WORTH_CAPITAL), take((4, 2), WORTH_TREASURE)];
        let chosen = choose(&open(), (0, 2), MOVE_POINTS, MOVE_POINTS, &goals, &nothing).unwrap();
        assert_eq!(chosen.goal, 1);
        assert_eq!(chosen.tiles.first(), Some(&(0, 2)));
        assert_eq!(chosen.tiles.last(), Some(&(4, 2)));
        assert!(chosen.arrives);
        assert_eq!(chosen.steps, 4, "onto the treasure");
        assert_eq!(chosen.cost, 4 * STEP);
    }

    #[test]
    fn of_goals_as_far_in_turns_the_worthiest_wins() {
        // Both are reached this turn: the mine is worth more than the treasure nearer.
        let goals = [take((3, 2), WORTH_TREASURE), take((6, 2), WORTH_SITE)];
        let chosen = choose(&open(), (0, 2), MOVE_POINTS, MOVE_POINTS, &goals, &nothing).unwrap();
        assert_eq!(chosen.goal, 1);
        // Equally worth: the nearer in points.
        let goals = [take((6, 2), WORTH_SITE), take((0, 4), WORTH_SITE)];
        let chosen = choose(&open(), (0, 2), MOVE_POINTS, MOVE_POINTS, &goals, &nothing).unwrap();
        assert_eq!(chosen.goal, 1);
        // A turn farther: the worth does not pull it there first.
        let goals = [take((12, 2), WORTH_CAPITAL), take((5, 2), WORTH_TREASURE)];
        let chosen = choose(&open(), (0, 2), MOVE_POINTS, MOVE_POINTS, &goals, &nothing).unwrap();
        assert_eq!(chosen.goal, 1);
    }

    #[test]
    fn a_foe_is_attacked_from_the_tile_before_it() {
        let goals = [fight((5, 2), WORTH_HERO)];
        let foe = |tile| tile == (5, 2);
        let chosen = choose(&open(), (0, 2), MOVE_POINTS, MOVE_POINTS, &goals, &foe).unwrap();
        assert!(chosen.arrives);
        assert_eq!(chosen.steps, 4, "up to the foe, not onto it");
        let attack = attack_cost(MOVE_POINTS);
        assert_eq!(chosen.cost, 4 * STEP + attack);
        // Standing next to it: it attacks without walking.
        let chosen = choose(&open(), (4, 1), MOVE_POINTS, MOVE_POINTS, &goals, &foe).unwrap();
        assert!(chosen.arrives);
        assert_eq!((chosen.steps, chosen.cost), (0, attack));
        // With a point left after the way it attacks still; with none it waits beside it.
        let chosen = choose(&open(), (0, 2), 4 * STEP + 1, MOVE_POINTS, &goals, &foe).unwrap();
        assert_eq!((chosen.arrives, chosen.cost), (true, 4 * STEP + 1));
        let chosen = choose(&open(), (0, 2), 4 * STEP, MOVE_POINTS, &goals, &foe).unwrap();
        assert_eq!((chosen.arrives, chosen.steps), (false, 4));
    }

    #[test]
    fn a_far_goal_is_walked_towards_as_far_as_the_points_go() {
        let goals = [fight((15, 2), WORTH_HERO)];
        let foe = |tile| tile == (15, 2);
        let chosen = choose(&open(), (0, 2), MOVE_POINTS, MOVE_POINTS, &goals, &foe).unwrap();
        assert!(!chosen.arrives);
        assert_eq!(chosen.steps, 11);
        assert_eq!(chosen.cost, MOVE_POINTS);
        // Points spent already: fewer steps.
        let chosen = choose(&open(), (0, 2), 3 * STEP, MOVE_POINTS, &goals, &foe).unwrap();
        assert_eq!(chosen.steps, 3);
        // None left: nothing to do this turn.
        assert_eq!(choose(&open(), (0, 2), 0, MOVE_POINTS, &goals, &foe), None);
    }

    #[test]
    fn goals_out_of_reach_or_in_the_way_are_left() {
        // Water cuts the treasure off; another figure stands on the mine.
        let map = TerrainMap::from_rows(&["....~...", "....~...", "....~..."]);
        let goals = [take((6, 1), WORTH_TREASURE), take((2, 0), WORTH_SITE)];
        let someone = |tile| tile == (2, 0);
        assert_eq!(
            choose(&map, (0, 1), MOVE_POINTS, MOVE_POINTS, &goals, &someone),
            None
        );
        // Where it stands already is nothing to go for.
        let goals = [take((0, 1), WORTH_SITE)];
        assert_eq!(
            choose(&map, (0, 1), MOVE_POINTS, MOVE_POINTS, &goals, &nothing),
            None
        );
        // Another figure in the way: it walks round.
        let goals = [take((3, 1), WORTH_SITE)];
        let wall = |tile: (usize, usize)| tile.0 == 2 && tile.1 < 2;
        let chosen = choose(&map, (0, 0), MOVE_POINTS, MOVE_POINTS, &goals, &wall).unwrap();
        assert!(chosen.tiles.iter().all(|&tile| !wall(tile)));
        assert!(chosen.arrives);
    }
}
