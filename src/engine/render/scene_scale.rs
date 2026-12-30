//! Keeps the frame rate by the size the 3D layer is drawn at (see
//! [`SceneRenderer::set_scale`]): it shrinks when frames take too long and grows back once
//! they do not.
//!
//! Frames that wait for the screen tell nothing of how much time is left over, so the only
//! way to learn whether a larger picture fits is to try it: each try that fails makes the
//! wait for the next one longer, so that the size settles. A smaller picture that is no
//! faster (the time goes elsewhere) is given up again.
//!
//! [`SceneRenderer::set_scale`]: super::scene_renderer::SceneRenderer::set_scale

use std::time::Duration;

/// The scales, in percent: from the whole picture down, a step at a time.
const WHOLE: u8 = 100;
const LEAST: u8 = 50;
const STEP: u8 = 10;
/// Frames are judged this long at a time (all but the longest, which may be a hitch), and
/// after a change this much later (making the pictures anew takes a moment by itself).
const JUDGED: Duration = Duration::from_millis(1000);
const SETTLES: Duration = Duration::from_millis(400);
/// On average this share longer than it should be still counts as in time.
const TOLERANCE: f64 = 1.10;
/// A smaller picture has to be this share faster to help. One that is not may still be on
/// the way to one that is: a frame that waits for the screen takes whole refreshes, however
/// little it is late. So it is given up, for a while, only this much smaller (percent; half
/// the pixels).
const HELPS: f64 = 0.97;
const TRIES: u8 = 30;
const GIVES_UP: Duration = Duration::from_secs(300);
/// How long all is well before a larger picture is tried, at first and at most.
const FIRST_WAIT: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_secs(160);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Change {
    Shrunk {
        /// The average frame (seconds) and the scale it shrank from, and has not been faster
        /// since.
        from: f64,
        at: u8,
    },
    Grown,
}

/// See the module.
#[derive(Debug, Clone)]
pub struct SceneScale {
    percent: u8,
    /// What is being judged: how long is left out of it, and the frames since.
    settling: Duration,
    judged: Duration,
    longest: Duration,
    frames: u32,
    /// The last change until it is judged.
    changed: Option<Change>,
    /// How long all has been well, and how long it has to be to try a larger picture.
    well: Duration,
    wait: Duration,
    /// How long shrinking is not tried.
    gave_up: Duration,
}

impl Default for SceneScale {
    fn default() -> Self {
        Self {
            percent: WHOLE,
            settling: SETTLES,
            judged: Duration::ZERO,
            longest: Duration::ZERO,
            frames: 0,
            changed: None,
            well: Duration::ZERO,
            wait: FIRST_WAIT,
            gave_up: Duration::ZERO,
        }
    }
}

impl SceneScale {
    /// The share of the screen's size (0..=1) to draw at.
    pub fn share(&self) -> f32 {
        f32::from(self.percent) / 100.0
    }

    /// A frame took `frame`, and should take `wanted`: true if the scale changed.
    pub fn record(&mut self, frame: Duration, wanted: Duration) -> bool {
        self.gave_up = self.gave_up.saturating_sub(frame);
        if !self.settling.is_zero() {
            self.settling = self.settling.saturating_sub(frame);
            return false;
        }
        self.judged += frame;
        self.longest = self.longest.max(frame);
        self.frames += 1;
        if self.judged < JUDGED || self.frames < 2 {
            return false;
        }
        let judged = std::mem::take(&mut self.judged);
        let others = judged - std::mem::take(&mut self.longest);
        let average = others.as_secs_f64() / f64::from(std::mem::take(&mut self.frames) - 1);
        let before = self.percent;
        if average > wanted.as_secs_f64() * TOLERANCE {
            self.behind(average);
        } else {
            self.in_time(judged);
        }
        if self.percent == before {
            return false;
        }
        self.settling = SETTLES;
        true
    }

    fn behind(&mut self, average: f64) {
        self.well = Duration::ZERO;
        let (mut from, mut at) = (average, self.percent);
        match self.changed.take() {
            Some(Change::Shrunk {
                from: slow,
                at: larger,
            }) if average > slow * HELPS => {
                if self.percent <= LEAST || larger - self.percent >= TRIES {
                    self.percent = larger;
                    self.gave_up = GIVES_UP;
                    return;
                }
                (from, at) = (slow, larger);
            }
            Some(Change::Grown) => self.wait = (self.wait * 2).min(LONGEST_WAIT),
            _ => {}
        }
        if self.gave_up.is_zero() && self.percent > LEAST {
            self.percent -= STEP;
            self.changed = Some(Change::Shrunk { from, at });
        }
    }

    fn in_time(&mut self, judged: Duration) {
        if self.changed.take() == Some(Change::Grown) {
            self.wait = FIRST_WAIT;
        }
        self.well += judged;
        if self.percent < WHOLE && self.well >= self.wait {
            self.well = Duration::ZERO;
            self.percent += STEP;
            self.changed = Some(Change::Grown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WANTED: Duration = Duration::from_nanos(16_666_667);

    /// Plays `seconds` of frames that take `cost` milliseconds at each share of the screen,
    /// never less than the screen's own `refresh` lets them; how often the scale changed.
    fn play(scale: &mut SceneScale, seconds: f64, refresh: f64, cost: impl Fn(f64) -> f64) -> u32 {
        let mut played = 0.0;
        let mut changes = 0;
        while played < seconds {
            let took = cost(f64::from(scale.share())).max(refresh);
            changes += u32::from(scale.record(Duration::from_secs_f64(took / 1000.0), WANTED));
            played += took / 1000.0;
        }
        changes
    }

    #[test]
    fn a_card_that_keeps_up_draws_the_whole_picture() {
        let mut scale = SceneScale::default();
        assert_eq!(play(&mut scale, 120.0, 16.6, |_| 12.0), 0);
        assert_eq!(scale.share(), 1.0);
    }

    #[test]
    fn a_slow_card_gets_a_smaller_picture_and_settles() {
        // 31 ms at full size, by the pixels: 21 at 80 %, so 70 % is the most that fits.
        let cost = |share: f64| 3.0 + 28.0 * share * share;
        let mut scale = SceneScale::default();
        play(&mut scale, 8.0, 16.6, cost);
        assert_eq!(scale.share(), 0.7);
        // It goes on trying 80 % now and then, but less and less often.
        let early = play(&mut scale, 120.0, 16.6, cost);
        play(&mut scale, 600.0, 16.6, cost);
        let late = play(&mut scale, 120.0, 16.6, cost);
        assert!(early >= 2 && late <= early, "{early} then {late}");
    }

    #[test]
    fn frames_of_whole_refreshes_hide_that_a_smaller_picture_helps() {
        // Two refreshes a frame until it fits into one, which it does at 70 %.
        let cost = |share: f64| (((3.0 + 28.0 * share * share) / 16.8).ceil()) * 16.6;
        let mut scale = SceneScale::default();
        play(&mut scale, 8.0, 16.6, cost);
        assert_eq!(scale.share(), 0.7);
    }

    #[test]
    fn the_picture_grows_back_once_there_is_time() {
        let mut scale = SceneScale::default();
        play(&mut scale, 20.0, 16.6, |share| 40.0 * share);
        assert!(scale.share() < 0.7);
        play(&mut scale, 120.0, 16.6, |_| 8.0);
        assert_eq!(scale.share(), 1.0);
    }

    #[test]
    fn a_smaller_picture_that_does_not_help_is_given_up() {
        let mut scale = SceneScale::default();
        let changes = play(&mut scale, 200.0, 16.6, |_| 30.0);
        assert_eq!(scale.share(), 1.0, "the time goes elsewhere");
        assert_eq!(changes, 4, "down to half the pixels once, and back");
    }

    #[test]
    fn it_never_goes_below_half_and_a_hitch_is_no_reason() {
        let mut scale = SceneScale::default();
        play(&mut scale, 60.0, 16.6, |share| 200.0 * share * share);
        assert!(scale.share() >= 0.5);
        let mut scale = SceneScale::default();
        for frame in 0..1200 {
            let took = if frame % 100 == 0 { 300 } else { 16 };
            assert!(!scale.record(Duration::from_millis(took), WANTED));
        }
    }
}
