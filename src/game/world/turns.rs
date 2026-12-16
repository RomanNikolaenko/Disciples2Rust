//! Turns on the world map: whose turn it is, the day, and how far a figure walks in one
//! turn.
//!
//! The sides take turns in a fixed order; a whole round of them is one day. Only the
//! player's side is played by a person yet: a side without one (the enemies, until the
//! map gets an AI) ends its turn as soon as it begins.
//!
//! A figure has movement points for each turn: a straight step costs
//! [`path::STRAIGHT`], a diagonal one [`path::DIAGONAL`], on any ground. Attacking an
//! enemy costs as much as stepping onto its tile. The points refill when the figure's
//! side begins its turn; points not spent are lost.
//!
//! The numbers ([`MOVE_POINTS`], equal costs on all ground) are placeholders until the
//! game's rules settle them.

use super::path;

/// Movement points a figure gets each turn: eight straight steps.
pub const MOVE_POINTS: u32 = 8 * path::STRAIGHT;

/// Who plays a side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Controller {
    /// A person at this computer.
    Human,
    /// Nobody yet: the side's turn ends as soon as it begins.
    Passive,
}

/// Whose turn it is, and the day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnOrder {
    sides: Vec<Controller>,
    current: usize,
    day: u32,
}

impl TurnOrder {
    /// Day 1, the first side's turn. `sides` in turn order; at least one should be
    /// [`Controller::Human`].
    pub fn new(sides: Vec<Controller>) -> Self {
        Self {
            sides,
            current: 0,
            day: 1,
        }
    }

    /// The first side's turn on `day` (from 1): a saved game going on.
    pub fn on_day(sides: Vec<Controller>, day: u32) -> Self {
        Self {
            day: day.max(1),
            ..Self::new(sides)
        }
    }

    /// The day, from 1: one round of all sides' turns.
    pub fn day(&self) -> u32 {
        self.day
    }

    /// The side whose turn it is (an index into the sides given to [`Self::new`]).
    #[cfg(test)]
    pub fn current(&self) -> usize {
        self.current
    }

    /// Ends the current side's turn: the next side with a person to play it begins (the
    /// sides between pass at once), a new day when the order starts over. Returns the
    /// sides whose turns began, in order, the last being the one now playing.
    pub fn end_turn(&mut self) -> Vec<usize> {
        let mut began = Vec::new();
        for _ in 0..self.sides.len() {
            self.current = (self.current + 1) % self.sides.len();
            if self.current == 0 {
                self.day += 1;
            }
            began.push(self.current);
            if self.sides[self.current] == Controller::Human {
                break;
            }
        }
        began
    }
}

/// For each step of `tiles` (a walk, its start first), the turn it is taken in: 0 now,
/// with `left` points still to spend, 1 the next turn with a full `per_turn` (the
/// figure's, [`MOVE_POINTS`] without skills), and so on. A step the figure cannot pay
/// this turn waits for the next; a step dearer than a whole turn's points is taken alone
/// in a turn of its own.
pub fn turns_of_steps(tiles: &[(usize, usize)], left: u32, per_turn: u32) -> Vec<u32> {
    let mut budget = left;
    let mut turn = 0;
    tiles
        .windows(2)
        .map(|pair| {
            let cost = path::step_cost(pair[0], pair[1]);
            if cost > budget {
                turn += 1;
                budget = per_turn;
            }
            budget = budget.saturating_sub(cost);
            turn
        })
        .collect()
}

/// The points the first `steps` steps of `tiles` cost.
pub fn cost_of_steps(tiles: &[(usize, usize)], steps: usize) -> u32 {
    tiles
        .windows(2)
        .take(steps)
        .map(|pair| path::step_cost(pair[0], pair[1]))
        .sum()
}

/// How a game on the map has ended, if it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No enemy figure is left.
    Victory,
    /// No figure of the player's is left, and no capital to hire a hero in.
    Defeat,
}

/// The outcome for figures whose owners are `players` (true: the player's), the player
/// holding a `capital` or not: defeat once the player has no figure left and no capital
/// to hire a new hero in, victory once the enemies have no figure left.
pub fn outcome(players: impl IntoIterator<Item = bool>, capital: bool) -> Option<Outcome> {
    let (mut mine, mut theirs) = (false, false);
    for player in players {
        if player {
            mine = true;
        } else {
            theirs = true;
        }
    }
    if !mine && !capital {
        Some(Outcome::Defeat)
    } else if !theirs {
        Some(Outcome::Victory)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_play_their_turns_and_the_rest_pass() {
        let mut order = TurnOrder::new(vec![Controller::Human, Controller::Passive]);
        assert_eq!((order.current(), order.day()), (0, 1));
        // The enemies' turn passes at once: the player's next turn is the next day.
        assert_eq!(order.end_turn(), [1, 0]);
        assert_eq!((order.current(), order.day()), (0, 2));
        order.end_turn();
        assert_eq!(order.day(), 3);

        // Two people at one computer play in turn; the day changes once both have.
        let mut order = TurnOrder::new(vec![
            Controller::Human,
            Controller::Passive,
            Controller::Human,
        ]);
        assert_eq!(order.end_turn(), [1, 2]);
        assert_eq!((order.current(), order.day()), (2, 1));
        assert_eq!(order.end_turn(), [0]);
        assert_eq!((order.current(), order.day()), (0, 2));

        // Nobody to play: one round passes instead of looping for ever.
        let mut order = TurnOrder::new(vec![Controller::Passive, Controller::Passive]);
        assert_eq!(order.end_turn(), [1, 0]);
        assert_eq!(order.day(), 2);
    }

    #[test]
    fn steps_fall_into_turns_by_their_cost() {
        let line: Vec<(usize, usize)> = (0..20).map(|x| (x, 0)).collect();
        let turns = turns_of_steps(&line, MOVE_POINTS, MOVE_POINTS);
        assert_eq!(turns.len(), 19);
        // Eight straight steps a turn.
        assert!(turns[..8].iter().all(|&turn| turn == 0), "{turns:?}");
        assert!(turns[8..16].iter().all(|&turn| turn == 1), "{turns:?}");
        assert!(turns[16..].iter().all(|&turn| turn == 2), "{turns:?}");
        // Points already spent this turn push the rest on.
        let turns = turns_of_steps(&line[..4], 25, MOVE_POINTS);
        assert_eq!(turns, [0, 0, 1]);
        // None left: everything waits for the next turn.
        assert_eq!(turns_of_steps(&line[..3], 0, MOVE_POINTS), [1, 1]);
        // A diagonal step dearer than what is left waits too.
        assert_eq!(
            turns_of_steps(&[(0, 0), (1, 0), (2, 1)], 20, MOVE_POINTS),
            [0, 1]
        );
        assert!(turns_of_steps(&line[..1], 0, MOVE_POINTS).is_empty());
        // A pathfinder's turn holds ten straight steps.
        let far = turns_of_steps(&line, 0, MOVE_POINTS + 2 * path::STRAIGHT);
        assert_eq!(far.iter().filter(|&&turn| turn == 1).count(), 10);
    }

    #[test]
    fn steps_cost_their_length() {
        let walk = [(0, 0), (1, 1), (2, 1), (3, 1)];
        assert_eq!(cost_of_steps(&walk, 0), 0);
        assert_eq!(cost_of_steps(&walk, 1), path::DIAGONAL);
        assert_eq!(cost_of_steps(&walk, 9), path::DIAGONAL + 2 * path::STRAIGHT);
    }

    #[test]
    fn the_game_ends_when_a_side_has_no_figures() {
        assert_eq!(outcome([true, false, false], false), None);
        assert_eq!(outcome([true, true], false), Some(Outcome::Victory));
        assert_eq!(outcome([false], false), Some(Outcome::Defeat));
        assert_eq!(outcome([], false), Some(Outcome::Defeat));
    }

    #[test]
    fn a_capital_hires_a_new_hero_after_the_last_falls() {
        assert_eq!(outcome([false], true), None);
        assert_eq!(outcome([true, false], true), None);
        assert_eq!(outcome([true], true), Some(Outcome::Victory));
    }
}
