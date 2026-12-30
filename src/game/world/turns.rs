//! Turns on the world map: whose turn it is, the day, and how far a figure walks in one
//! turn.
//!
//! The sides take turns in a fixed order; a whole round of them is one day. The player's
//! side is played by a person, the rival's by the game (see [`super::ai`]) or, with two
//! players at one computer, by a second person; a side nobody plays ends its turn as
//! soon as it begins. Neutral figures belong to no side: they never take a turn, they
//! stand guard.
//!
//! A figure has movement points for each turn: a step costs [`path::STEP`] on open ground,
//! straight or across a corner, less on a road and more in the woods and hills (see
//! [`path::ground_cost`]). Attacking an enemy takes half of all the points the figure has a
//! turn, however many are left, in place of the step onto its tile (see [`attack_cost`]).
//! Either may begin while any points are left, and then takes them all if it costs more.
//! The points refill when the figure's side begins its turn; points not spent are lost.
//!
//! The costs, and that the last step needs only a point, follow Gallean (see
//! [`super::path`]); how many points a figure has is the owner's.

use super::path;

/// Movement points a figure gets each turn without skills and items: eleven steps.
pub const MOVE_POINTS: u32 = 11 * path::STEP;

/// What an attack takes of all the points a figure has a turn, percent.
const ATTACK_PERCENT: u32 = 50;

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

/// The points an attack takes from a figure that has `per_turn` each turn: a share of them
/// all, not of those left.
pub fn attack_cost(per_turn: u32) -> u32 {
    (per_turn * ATTACK_PERCENT).div_ceil(100)
}

/// The `costs` of a walk (see [`path::step_costs`]) whose last step is not walked but an
/// attack, for a figure with `left` points this turn and `per_turn` each turn: the attack
/// takes its cost, or what is left by then if that is less.
pub fn with_attack(costs: Vec<u32>, left: u32, per_turn: u32) -> Vec<u32> {
    with_last(costs, left, per_turn, attack_cost(per_turn))
}

/// The same for a spy's walk up to its mark, whose last step is its deed there: that takes
/// all that is left of its turn.
pub fn with_deed(costs: Vec<u32>, left: u32, per_turn: u32) -> Vec<u32> {
    with_last(costs, left, per_turn, per_turn)
}

fn with_last(mut costs: Vec<u32>, left: u32, per_turn: u32, cost: u32) -> Vec<u32> {
    if let Some((last, walked)) = costs.split_last_mut() {
        let full = |budget: u32| if budget == 0 { per_turn } else { budget };
        let budget = walked
            .iter()
            .fold(left, |budget, &cost| full(budget).saturating_sub(cost));
        *last = cost.min(full(budget));
    }
    costs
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
    /// The rival's last figure fell (neutrals do not count).
    Victory,
    /// The rival took the player's capital, or the player has no figure left and no
    /// capital to hire a hero in.
    Defeat,
}

/// The outcome for figures of `owners`, the player holding a `capital` or not (`lost`:
/// the rival took it), after a figure of `fell` left the map: defeat once the capital is
/// lost, or the player has no figure left and no capital to hire a new hero in; victory
/// once the rival's last figure fell. (On a map without a rival nobody else's fall wins.)
pub fn outcome(
    owners: impl IntoIterator<Item = Owner>,
    fell: Option<Owner>,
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
    } else if !theirs && fell == Some(Owner::Rival) {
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
        let line = [path::STEP; 25];
        let turns = turns_of_steps(&line, MOVE_POINTS, MOVE_POINTS);
        assert_eq!(turns.len(), 25);
        // Eleven steps a turn.
        assert!(turns[..11].iter().all(|&turn| turn == 0), "{turns:?}");
        assert!(turns[11..22].iter().all(|&turn| turn == 1), "{turns:?}");
        assert!(turns[22..].iter().all(|&turn| turn == 2), "{turns:?}");
        // Points already spent this turn push the rest on; what is left of them still
        // begins a step.
        let turns = turns_of_steps(&line[..4], 5, MOVE_POINTS);
        assert_eq!(turns, [0, 0, 0, 1]);
        // None left: everything waits for the next turn.
        assert_eq!(turns_of_steps(&line[..2], 0, MOVE_POINTS), [1, 1]);
        // A dear step takes what is left, and the next turn starts in full.
        assert_eq!(turns_of_steps(&[2, 4, 22, 2], 4, 22), [0, 0, 1, 2]);
        assert!(turns_of_steps(&[], 0, MOVE_POINTS).is_empty());
        // A pathfinder's turn holds thirteen steps.
        let far = turns_of_steps(&line, 0, MOVE_POINTS + 2 * path::STEP);
        assert_eq!(far.iter().filter(|&&turn| turn == 1).count(), 13);
    }

    #[test]
    fn an_attack_takes_half_of_all_the_points_not_of_those_left() {
        assert_eq!(MOVE_POINTS, 22);
        assert_eq!(attack_cost(MOVE_POINTS), 11);
        // A pathfinder's, and an odd number of points: rounded up.
        assert_eq!((attack_cost(26), attack_cost(15)), (13, 8));

        // Rested, or after two steps: as much.
        assert_eq!(with_attack(vec![2], 22, 22), [11]);
        assert_eq!(with_attack(vec![2, 2, 2], 22, 22), [2, 2, 11]);
        assert_eq!(with_attack(vec![2], 16, 22), [11]);
        // With fewer left it takes those, and still begins.
        let costs = with_attack(vec![2, 2, 2], 7, 22);
        assert_eq!(costs, [2, 2, 3]);
        assert_eq!(turns_of_steps(&costs, 7, 22), [0, 0, 0]);
        // Nothing left when it gets there: it attacks the next turn, rested.
        let costs = with_attack(vec![2, 2, 2], 4, 22);
        assert_eq!(costs, [2, 2, 11]);
        assert_eq!(turns_of_steps(&costs, 4, 22), [0, 0, 1]);
        assert!(with_attack(Vec::new(), 22, 22).is_empty());
    }

    #[test]
    fn a_spys_deed_takes_the_rest_of_its_turn() {
        assert_eq!(with_deed(vec![2, 2, 2], 22, 22), [2, 2, 18]);
        assert_eq!(with_deed(vec![2, 2, 2], 7, 22), [2, 2, 3]);
        // Nothing left when it gets there: the deed takes the next turn whole.
        assert_eq!(with_deed(vec![2, 2, 2], 4, 22), [2, 2, 22]);
    }

    use Owner::{Neutral, Player, Rival};

    #[test]
    fn the_game_ends_when_a_side_has_no_figures() {
        assert_eq!(
            outcome([Player, Rival, Rival], Some(Rival), false, false),
            None
        );
        assert_eq!(
            outcome([Player, Player], Some(Rival), false, false),
            Some(Outcome::Victory)
        );
        assert_eq!(
            outcome([Rival], Some(Rival), false, false),
            Some(Outcome::Defeat)
        );
        assert_eq!(
            outcome([], Some(Rival), false, false),
            Some(Outcome::Defeat)
        );
    }

    #[test]
    fn neutrals_are_nobody_to_beat() {
        assert_eq!(
            outcome([Player, Neutral], Some(Rival), true, false),
            Some(Outcome::Victory)
        );
        assert_eq!(
            outcome([Player, Rival, Neutral], Some(Rival), true, false),
            None
        );
        assert_eq!(
            outcome([Neutral], Some(Rival), false, false),
            Some(Outcome::Defeat)
        );
    }

    #[test]
    fn a_map_without_a_rival_is_not_won_by_other_falls() {
        // A spy of the player's put to death, or a neutral beaten.
        assert_eq!(outcome([Player, Neutral], Some(Player), true, false), None);
        assert_eq!(outcome([Player], Some(Neutral), false, false), None);
        assert_eq!(
            outcome([Neutral], Some(Player), false, false),
            Some(Outcome::Defeat)
        );
    }

    #[test]
    fn a_capital_hires_a_new_hero_after_the_last_falls() {
        assert_eq!(outcome([Rival], Some(Rival), true, false), None);
        assert_eq!(outcome([Player, Rival], Some(Rival), true, false), None);
        assert_eq!(
            outcome([Player], Some(Rival), true, false),
            Some(Outcome::Victory)
        );
    }

    #[test]
    fn losing_the_capital_loses_the_game() {
        assert_eq!(
            outcome([Player, Rival], Some(Rival), false, true),
            Some(Outcome::Defeat)
        );
        assert_eq!(
            outcome([Player], Some(Rival), false, true),
            Some(Outcome::Defeat)
        );
    }
}
