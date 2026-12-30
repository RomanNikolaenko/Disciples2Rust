//! How the game is played: for now how fast its animations go.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GameplaySettings {
    /// Set with + and - during a game.
    pub animation_speed: AnimationSpeed,
}

impl GameplaySettings {
    pub(super) fn sanitized(self) -> Self {
        Self {
            animation_speed: self.animation_speed.snapped(),
        }
    }
}

/// How fast those on the map walk and a battle goes, in percent of the usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AnimationSpeed(u16);

impl AnimationSpeed {
    pub const SLOWEST: Self = Self(50);
    pub const FASTEST: Self = Self(400);
    /// What + and - change it by.
    const STEP: u16 = 10;

    /// How many times as fast as usual.
    pub fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    /// A step faster; the fastest stays.
    pub fn faster(self) -> Self {
        Self(self.0.saturating_add(Self::STEP)).snapped()
    }

    /// A step slower; the slowest stays.
    pub fn slower(self) -> Self {
        Self(self.0.saturating_sub(Self::STEP)).snapped()
    }

    /// The nearest that + and - come to.
    fn snapped(self) -> Self {
        let within = self.0.clamp(Self::SLOWEST.0, Self::FASTEST.0);
        Self((within + Self::STEP / 2) / Self::STEP * Self::STEP)
    }
}

impl Default for AnimationSpeed {
    fn default() -> Self {
        Self(100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plus_and_minus_go_by_a_tenth_and_stop_at_the_ends() {
        let mut speed = AnimationSpeed::default();
        assert_eq!(speed.factor(), 1.0);
        assert_eq!(speed.faster().factor(), 1.1);
        assert_eq!(speed.slower().factor(), 0.9);
        for _ in 0..50 {
            speed = speed.slower();
        }
        assert_eq!(speed.factor(), 0.5);
        let mut steps = 0;
        while speed != AnimationSpeed::FASTEST {
            speed = speed.faster();
            steps += 1;
        }
        assert_eq!((steps, speed.factor()), (35, 4.0));
        assert_eq!(speed.faster(), speed);
    }

    #[test]
    fn a_speed_from_a_file_becomes_one_of_those_there_are() {
        for (written, taken) in [(0, 50), (100, 100), (75, 80), (173, 170), (u16::MAX, 400)] {
            assert_eq!(AnimationSpeed(written).snapped(), AnimationSpeed(taken));
        }
    }
}
