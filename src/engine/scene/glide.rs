//! Smooth moves of a view's center: a critically damped spring pulls it to a target, so
//! it starts and stops softly, never overshoots, and may be given a new target at any
//! moment without a jump. The same time makes the same move at any frame rate.
//!
//! The feel (the spring and its times) follows Gallean's `WorldCamera` (Apache-2.0, see
//! licenses/GALLEAN.md).

use glam::Vec2;

/// About how long (seconds) the center trails behind a target that moves: short under
/// the keys and the screen's edges, longer when the view travels to a place.
const PAN_TIME: f32 = 0.0625;
const FOCUS_TIME: f32 = 0.22;
/// Close enough (map units) and slow enough (map units a second) to have arrived.
const ARRIVED: f32 = 0.002;
const STOPPED: f32 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pull {
    target: Vec2,
    time: f32,
    /// Panned by hand, rather than sent to a place.
    by_hand: bool,
}

/// Where a view's center is heading, if anywhere, and how fast it goes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Glide {
    pull: Option<Pull>,
    velocity: Vec2,
}

impl Glide {
    /// Where a pan by hand from `center` counts from: the point an earlier pan is still
    /// heading for. A travel to a place is given up where the center is.
    pub fn pan_origin(&self, center: Vec2) -> Vec2 {
        self.pull
            .filter(|pull| pull.by_hand)
            .map_or(center, |pull| pull.target)
    }

    /// Heads for `target` closely: panning.
    pub fn pan_to(&mut self, target: Vec2) {
        self.head_for(target, PAN_TIME, true);
    }

    /// Travels to `target`: showing a place.
    pub fn focus_on(&mut self, target: Vec2) {
        self.follow(target, 1.0);
    }

    /// Keeps after someone who is at `target` now and goes `pace` times as fast as usual.
    /// The root is between a view that lags far behind a fast one and one that darts to it
    /// as it sets off.
    pub fn follow(&mut self, target: Vec2, pace: f32) {
        self.head_for(target, FOCUS_TIME / pace.max(1.0).sqrt(), false);
    }

    fn head_for(&mut self, target: Vec2, time: f32, by_hand: bool) {
        if target.is_finite() {
            self.pull = Some(Pull {
                target,
                time,
                by_hand,
            });
        }
    }

    /// The view was moved by `offset` some other way (a zoom about the pointer): the
    /// target moves along.
    pub fn shift(&mut self, offset: Vec2) {
        if let Some(pull) = &mut self.pull
            && offset.is_finite()
        {
            pull.target += offset;
        }
    }

    /// Stays where the view is.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// The center `dt` seconds on from `center`.
    pub fn step(&mut self, center: Vec2, dt: f32) -> Vec2 {
        let Some(Pull { target, time, .. }) = self.pull else {
            return center;
        };
        if !dt.is_finite() || dt <= 0.0 {
            return center;
        }
        // The exact solution of a critically damped spring over `dt`.
        let frequency = 2.0 / time;
        let decay = (-frequency * dt).exp();
        let offset = center - target;
        let drive = (self.velocity + offset * frequency) * dt;
        self.velocity = (self.velocity - drive * frequency) * decay;
        let next = target + (offset + drive) * decay;
        if next.distance(target) < ARRIVED && self.velocity.length() < STOPPED {
            self.stop();
            return target;
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `center` after `seconds` of steps of `dt`.
    fn run(glide: &mut Glide, mut center: Vec2, seconds: f32, dt: f32) -> Vec2 {
        for _ in 0..(seconds / dt).round() as usize {
            center = glide.step(center, dt);
        }
        center
    }

    #[test]
    fn it_arrives_without_overshooting() {
        let mut glide = Glide::default();
        let target = Vec2::new(10.0, -4.0);
        glide.focus_on(target);
        let mut center = Vec2::ZERO;
        let mut left = center.distance(target);
        for _ in 0..240 {
            center = glide.step(center, 1.0 / 60.0);
            let now = center.distance(target);
            assert!(now <= left + 1e-4, "{now} after {left}");
            left = now;
        }
        assert_eq!(center, target);
        // Arrived: it rests there.
        assert_eq!(glide, Glide::default());
        assert_eq!(glide.step(center, 1.0), center);
    }

    #[test]
    fn the_frame_rate_does_not_change_the_move() {
        let at = |dt: f32| {
            let mut glide = Glide::default();
            glide.focus_on(Vec2::new(8.0, 3.0));
            run(&mut glide, Vec2::ZERO, 0.2, dt)
        };
        let (slow, fast) = (at(1.0 / 20.0), at(1.0 / 200.0));
        assert!(slow.abs_diff_eq(fast, 1e-3), "{slow} and {fast}");
        assert!(slow.x > 1.0 && slow.x < 8.0, "on its way: {slow}");
    }

    #[test]
    fn a_pan_adds_up_and_takes_over_from_a_travel() {
        let mut glide = Glide::default();
        let center = Vec2::new(5.0, 5.0);
        assert_eq!(glide.pan_origin(center), center);
        glide.pan_to(center + Vec2::X);
        // Pushed again before it got there: from where it was heading.
        assert_eq!(glide.pan_origin(center), center + Vec2::X);
        // A travel is given up where the view is.
        glide.focus_on(Vec2::new(40.0, 40.0));
        assert_eq!(glide.pan_origin(center), center);
    }

    #[test]
    fn whoever_is_followed_stays_near_the_center_however_fast() {
        for pace in [0.5, 1.0, 4.0, 8.0] {
            let mut glide = Glide::default();
            let (mut center, mut walker) = (Vec2::ZERO, Vec2::ZERO);
            for _ in 0..240 {
                walker.x += 2.2 * pace / 60.0;
                glide.follow(walker, pace);
                center = glide.step(center, 1.0 / 60.0);
                let behind = walker.x - center.x;
                assert!((0.0..1.5).contains(&behind), "{behind} behind at {pace}");
            }
            // Panned by hand: from where the view is, not from the walker.
            assert_eq!(glide.pan_origin(center), center);
            // It stopped: the view comes to rest on it.
            glide.follow(walker, pace);
            assert_eq!(run(&mut glide, center, 3.0, 1.0 / 60.0), walker);
        }
    }

    #[test]
    fn a_shift_moves_the_target_and_nonsense_changes_nothing() {
        let mut glide = Glide::default();
        glide.shift(Vec2::ONE);
        assert_eq!(glide, Glide::default(), "nothing to shift");
        glide.pan_to(Vec2::new(2.0, 2.0));
        glide.shift(Vec2::ONE);
        glide.pan_to(Vec2::NAN);
        glide.shift(Vec2::NAN);
        assert_eq!(glide.step(Vec2::ZERO, f32::NAN), Vec2::ZERO);
        assert_eq!(glide.step(Vec2::ZERO, 0.0), Vec2::ZERO);
        assert_eq!(run(&mut glide, Vec2::ZERO, 3.0, 0.02), Vec2::new(3.0, 3.0));
        glide.pan_to(Vec2::ZERO);
        glide.stop();
        assert_eq!(glide.step(Vec2::ONE, 0.5), Vec2::ONE);
    }
}
