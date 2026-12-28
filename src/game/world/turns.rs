//! Turns on the world map: whose turn it is, the day, and how far a figure walks in one
//! turn.
//!
//! The sides take turns in a fixed order; a whole round of them is one day. The player's
//! side is played by a person, the rival's by the game (see [`super::ai`]) or, with two
//! players at one computer, by a second person; a side nobody plays ends its turn as
//! soon as it begins. Neutral figures belong to no side: they never take a turn, they
//! stand guard.
//!
//! A figure has movement points for each turn: a straight step costs
//! [`path::STRAIGHT`] on open ground, a diagonal one [`path::DIAGONAL`], less on a road
//! and more in the woods and hills (see [`path::ground_cost`]). Attacking an enemy costs
//! as much as stepping onto its tile. A step may begin while any points are left, and
//! then takes them all if it costs more. The points refill when the figure's side begins
//! its turn; points not spent are lost.
//!
//! What ground costs, and that the last step needs only a point, follow Gallean (see
//! [`super::path`]); [`MOVE_POINTS`] is a placeholder until the game's rules settle it.

use super::path;

/// Movement points a figure gets each turn: eight straight steps.
pub const MOVE_POINTS: u32 = 8 * path::STRAIGHT;

/// Who plays a side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Controller {
    /// A person at this computer.
    Human,
    /// The game: the side's turn goes on until its figures have done what they would.
    Ai,
    /// Nobody: the side's turn ends as soon as it begins.
    Passive,
}

/// Whose a figure on the map is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// The player's: the Order of Dawn's.
    Player,
    /// The rival's: the Ash Forge's, played by the game or by a second player.
    Rival,
    /// Nobody's: a guard that never leaves its tile.
    Neutral,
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
        Self::resumed(sides, day, 0)
    }

    /// Side `current`'s turn on `day` (from 1): a saved game going on, saved in that
    /// side's turn (a side out of range: the first's).
    pub fn resumed(sides: Vec<Controller>, day: u32, current: usize) -> Self {
        let current = if current < sides.len() { current } else { 0 };
        Self {
            current,
            day: day.max(1),
            ..Self::new(sides)
        }
    }

    /// The day, from 1: one round of all sides' turns.
    pub fn day(&self) -> u32 {
        self.day
    }

    /// The side whose turn it is (an index into the sides given to [`Self::new`]).
    pub fn current(&self) -> usize {
        self.current
    }

    /// Who plays the side whose turn it is.
    pub fn controller(&self) -> Controller {
        self.controller_of(self.current)
    }

    /// Who plays `side` (one out of range: nobody).
    pub fn controller_of(&self, side: usize) -> Controller {
        self.sides.get(side).copied().unwrap_or(Controller::Passive)
    }

    /// Ends the current side's turn: the next side someone plays (a person or the game)
    /// begins (the sides between pass at once), a new day when the order starts over.
    /// Returns the sides whose turns began, in order, the last being the one now
    /// playing.
    pub fn end_turn(&mut self) -> Vec<usize> {
        let mut began = Vec::new();
        for _ in 0..self.sides.len() {
            self.current = (self.current + 1) % self.sides.len();
            if self.current == 0 {
                self.day += 1;
            }
            began.push(self.current);
            if self.sides[self.current] != Controller::Passive {
                break;
            }
        }
        began
    }
}

/// For each step of a walk costing `costs` (see [`path::step_costs`]), the turn it is
/// taken in: 0 now, with `left` points still to spend, 1 the next turn with a full
/// `per_turn` (the figure's, [`MOVE_POINTS`] without skills), and so on. A step begins
/// while any points are left; with none it waits for the next turn.
pub fn turns_of_steps(costs: &[u32], left: u32, per_turn: u32) -> Vec<u32> {
    let mut budget = left;
    let mut turn = 0;
    costs
        .iter()
        .map(|&cost| {
            if budget == 0 {
                turn += 1;
                budget = per_turn;
            }
            budget = budget.saturating_sub(cost);
            turn
        })
        .collect()
}

/// How a game on the map has ended, if it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No figure of the rival's is left (neutrals do not count).
    Victory,
    /// The rival took the player's capital, or the player has no figure left and no
    /// capital to hire a hero in.
    Defeat,
}

/// The outcome for figures of `owners`, the player holding a `capital` or not (`lost`:
/// the rival took it): defeat once the capital is lost, or the player has no figure left
/// and no capital to hire a new hero in; victory once the rival has no figure left.
pub fn outcome(
    owners: impl IntoIterator<Item = Owner>,
    capital: bool,
    lost: bool,
) -> Option<Outcome> {
    let (mut mine, mut theirs) = (false, false);
    for owner in owners {
        match owner {
            Owner::Player => mine = true,
            Owner::Rival => theirs = true,
            Owner::Neutral => {}
        }
    }
    if lost || (!mine && !capital) {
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
    fn the_rival_plays_its_turn_before_the_next_day() {
        let mut order = TurnOrder::new(vec![Controller::Human, Controller::Ai]);
        assert_eq!(order.controller(), Controller::Human);
        // The rival's turn begins on the same day; it ends it once done.
        assert_eq!(order.end_turn(), [1]);
        assert_eq!((order.current(), order.day()), (1, 1));
        assert_eq!(order.controller(), Controller::Ai);
        assert_eq!(order.end_turn(), [0]);
        assert_eq!((order.current(), order.day()), (0, 2));
        // A saved game goes on with the player's turn.
        let order = TurnOrder::on_day(vec![Controller::Human, Controller::Ai], 5);
        assert_eq!((order.current(), order.day()), (0, 5));
    }

    #[test]
    fn a_saved_game_goes_on_in_the_side_it_was_saved_in() {
        let sides = vec![Controller::Human, Controller::Human];
        let order = TurnOrder::resumed(sides.clone(), 4, 1);
        assert_eq!((order.current(), order.day()), (1, 4));
        assert_eq!(order.controller_of(1), Controller::Human);
        assert_eq!(order.controller_of(2), Controller::Passive);
        // The second player's turn ends: the first's begins on the next day.
        let mut order = order;
        assert_eq!(order.end_turn(), [0]);
        assert_eq!((order.current(), order.day()), (0, 5));
        // A side the order does not have, or day 0, falls back to the first side and day.
        let order = TurnOrder::resumed(sides, 0, 7);
        assert_eq!((order.current(), order.day()), (0, 1));
    }

    #[test]
    fn steps_fall_into_turns_by_their_cost() {
        let line = [path::STRAIGHT; 19];
        let turns = turns_of_steps(&line, MOVE_POINTS, MOVE_POINTS);
        assert_eq!(turns.len(), 19);
        // Eight straight steps a turn.
        assert!(turns[..8].iter().all(|&turn| turn == 0), "{turns:?}");
        assert!(turns[8..16].iter().all(|&turn| turn == 1), "{turns:?}");
        assert!(turns[16..].iter().all(|&turn| turn == 2), "{turns:?}");
        // Points already spent this turn push the rest on; what is left of them still
        // begins a step.
        let turns = turns_of_steps(&line[..4], 25, MOVE_POINTS);
        assert_eq!(turns, [0, 0, 0, 1]);
        // None left: everything waits for the next turn.
        assert_eq!(turns_of_steps(&line[..2], 0, MOVE_POINTS), [1, 1]);
        // A dear step takes what is left, and the next turn starts in full.
        assert_eq!(
            turns_of_steps(&[path::STRAIGHT, 2 * path::DIAGONAL, 80, 10], 20, 80),
            [0, 0, 1, 2]
        );
        assert!(turns_of_steps(&[], 0, MOVE_POINTS).is_empty());
        // A pathfinder's turn holds ten straight steps.
        let far = turns_of_steps(&line, 0, MOVE_POINTS + 2 * path::STRAIGHT);
        assert_eq!(far.iter().filter(|&&turn| turn == 1).count(), 10);
    }

    use Owner::{Neutral, Player, Rival};

    #[test]
    fn the_game_ends_when_a_side_has_no_figures() {
        assert_eq!(outcome([Player, Rival, Rival], false, false), None);
        assert_eq!(
            outcome([Player, Player], false, false),
            Some(Outcome::Victory)
        );
        assert_eq!(outcome([Rival], false, false), Some(Outcome::Defeat));
        assert_eq!(outcome([], false, false), Some(Outcome::Defeat));
    }

    #[test]
    fn neutrals_are_nobody_to_beat() {
        assert_eq!(
            outcome([Player, Neutral], true, false),
            Some(Outcome::Victory)
        );
        assert_eq!(outcome([Player, Rival, Neutral], true, false), None);
        assert_eq!(outcome([Neutral], false, false), Some(Outcome::Defeat));
    }

    #[test]
    fn a_capital_hires_a_new_hero_after_the_last_falls() {
        assert_eq!(outcome([Rival], true, false), None);
        assert_eq!(outcome([Player, Rival], true, false), None);
        assert_eq!(outcome([Player], true, false), Some(Outcome::Victory));
    }

    #[test]
    fn losing_the_capital_loses_the_game() {
        assert_eq!(outcome([Player, Rival], false, true), Some(Outcome::Defeat));
        assert_eq!(outcome([Player], false, true), Some(Outcome::Defeat));
    }
}
