//! Dragging things with the pointer, and telling a double click from two clicks.

use std::time::{Duration, Instant};

/// Two clicks no further apart than this are a double one (as Windows has it).
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// What the pointer went down on, if that may be dragged: it is held until the pointer
/// has gone some way with it, dragged after that, and let go when the pointer comes up.
/// (So a click on it stays a click, however unsteady the hand.)
#[derive(Debug, Clone, Copy)]
pub struct Drag<T> {
    held: Option<Held<T>>,
}

#[derive(Debug, Clone, Copy)]
struct Held<T> {
    what: T,
    /// Where the pointer went down.
    from: [f32; 2],
    dragged: bool,
}

impl<T> Default for Drag<T> {
    fn default() -> Self {
        Self { held: None }
    }
}

impl<T: Copy> Drag<T> {
    /// The pointer went down on `what`, at `at`.
    pub fn hold(&mut self, what: T, at: [f32; 2]) {
        self.held = Some(Held {
            what,
            from: at,
            dragged: false,
        });
    }

    /// The pointer moved to `at`: what is held is dragged once it is `far` from where it
    /// went down. Returns what begins to be dragged with this move.
    pub fn moved(&mut self, at: [f32; 2], far: f32) -> Option<T> {
        let held = self.held.as_mut().filter(|held| !held.dragged)?;
        let [x, y] = [0, 1].map(|axis| at[axis] - held.from[axis]);
        held.dragged = x.hypot(y) >= far;
        held.dragged.then_some(held.what)
    }

    /// What is being dragged.
    pub fn dragged(&self) -> Option<T> {
        self.held
            .as_ref()
            .filter(|held| held.dragged)
            .map(|held| held.what)
    }

    /// The pointer came up: what was dragged, now let go. `None` if it was only held (a
    /// click, then).
    pub fn release(&mut self) -> Option<T> {
        let dragged = self.dragged();
        self.held = None;
        dragged
    }
}

/// The last click, for the next one to be told as a double one.
#[derive(Debug, Clone, Copy)]
pub struct DoubleClick<T> {
    last: Option<(T, Instant)>,
}

impl<T> Default for DoubleClick<T> {
    fn default() -> Self {
        Self { last: None }
    }
}

impl<T: Copy + PartialEq> DoubleClick<T> {
    /// A click on `what` at the time `now`: whether it is the second of a double one. (A
    /// third begins anew.)
    pub fn click(&mut self, what: T, now: Instant) -> bool {
        let double = self.last.take().is_some_and(|(last, at)| {
            last == what && now.saturating_duration_since(at) <= DOUBLE_CLICK
        });
        if !double {
            self.last = Some((what, now));
        }
        double
    }

    /// What was clicked is no longer there: the next click is a first one.
    pub fn forget(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_held_is_dragged_once_the_pointer_has_gone_far_enough() {
        let mut drag = Drag::default();
        assert_eq!(drag.moved([90.0, 90.0], 5.0), None, "nothing is held");
        drag.hold('a', [10.0, 10.0]);
        assert_eq!(drag.moved([13.0, 12.0], 5.0), None);
        assert_eq!(drag.dragged(), None);
        // The whole way counts, not one axis of it.
        assert_eq!(drag.moved([14.0, 13.0], 5.0), Some('a'));
        assert_eq!(drag.dragged(), Some('a'));
        // It begins once, and goes on even back where it began.
        assert_eq!(drag.moved([10.0, 10.0], 5.0), None);
        assert_eq!(drag.dragged(), Some('a'));
        assert_eq!(drag.release(), Some('a'));
        assert_eq!(drag.release(), None);
    }

    #[test]
    fn a_press_that_went_nowhere_drags_nothing() {
        let mut drag = Drag::default();
        drag.hold(7, [0.0, 0.0]);
        drag.moved([2.0, 2.0], 5.0);
        assert_eq!(drag.release(), None);
        assert_eq!(drag.moved([50.0, 0.0], 5.0), None, "it was let go");
    }

    #[test]
    fn two_quick_clicks_on_one_thing_are_a_double_one() {
        let start = Instant::now();
        let after = |millis: u64| start + Duration::from_millis(millis);
        let mut clicks = DoubleClick::default();
        assert!(!clicks.click(1, after(0)));
        assert!(clicks.click(1, after(300)));
        // The third is the first of the next.
        assert!(!clicks.click(1, after(400)));
        assert!(!clicks.click(2, after(500)), "another thing");
        assert!(!clicks.click(2, after(1100)), "too late");
        assert!(clicks.click(2, after(1600)));
        clicks.click(3, after(2000));
        clicks.forget();
        assert!(!clicks.click(3, after(2100)));
    }
}
