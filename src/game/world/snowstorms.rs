//! Snowstorms over the snow land: now and then one gathers over a place taken at random,
//! blows for a while, drifting slowly with the wind, and dies down. They are only to be
//! looked at: nobody is slowed, hidden or hurt by them, and they are not saved.

use glam::Vec2;

use super::lands::LandMap;

/// How long (seconds) a storm takes to gather and to die down.
const GATHERING: f32 = 5.0;
const DYING: f32 = 6.0;
/// How fast (tiles a second) it moves with the wind.
const DRIFT: f32 = 0.3;
/// How many places are tried for a storm, and how much of the ground under it is to be
/// its own land: the first place with that much is taken, or the best one tried.
const TRIES: usize = 12;
const OWN_GROUND: f32 = 0.85;

/// Where and how often snowstorms blow (`[land.snowstorms]` in the lands' data). The
/// pairs are the least and the most of what each storm draws at random.
#[derive(Debug, Clone, PartialEq)]
pub struct SnowstormRules {
    /// The land they blow over (0-based).
    pub land: usize,
    /// Tiles from a storm's middle to its rim.
    pub radius: [f32; 2],
    /// How long one blows, from its first flakes to its last.
    pub seconds: [f32; 2],
    /// The quiet between two of them.
    pub calm: [f32; 2],
    /// Flakes in the air over a tile.
    pub flakes: f32,
}

/// A storm as it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Storm {
    /// Map point of its middle.
    pub center: Vec2,
    pub radius: f32,
    /// Seconds since its first flakes.
    pub age: f32,
    /// How long it blows.
    seconds: f32,
}

impl Storm {
    /// How strongly it blows now: 0..1.
    pub fn strength(&self) -> f32 {
        let gathered = self.age / GATHERING;
        let left = (self.seconds - self.age) / DYING;
        let share = gathered.min(left).clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    }

    #[cfg(test)]
    pub fn blowing(center: Vec2, radius: f32, age: f32) -> Self {
        Self {
            center,
            radius,
            age,
            seconds: f32::INFINITY,
        }
    }
}

/// The snowstorms of a map, one at a time.
#[derive(Debug)]
pub struct Snowstorms {
    rules: SnowstormRules,
    rng: u64,
    /// Seconds until the next one, while none blows.
    calm: f32,
    storm: Option<Storm>,
}

impl Snowstorms {
    pub fn new(rules: SnowstormRules, seed: u64) -> Self {
        let mut storms = Self {
            rules,
            // xorshift never leaves 0.
            rng: seed | 1,
            calm: 0.0,
            storm: None,
        };
        // The first one does not keep the player waiting as long as the others.
        storms.calm = storms.between(storms.rules.calm) * 0.5;
        storms
    }

    pub fn rules(&self) -> &SnowstormRules {
        &self.rules
    }

    /// The storm that blows now.
    pub fn storm(&self) -> Option<Storm> {
        self.storm
    }

    #[cfg(test)]
    pub fn set_storm(&mut self, storm: Option<Storm>) {
        self.storm = storm;
    }

    /// Moves the weather on by `dt` seconds; `wind` is where the wind blows (a unit map
    /// direction).
    pub fn update(&mut self, dt: f32, lands: &LandMap, wind: Vec2) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if let Some(storm) = &mut self.storm {
            storm.age += dt;
            storm.center += wind * (DRIFT * dt);
            // Its land taken by another, or left behind, it dies down.
            if own_land(lands, storm.center) != Some(self.rules.land) {
                storm.seconds = storm.seconds.min(storm.age + DYING);
            }
            if storm.age >= storm.seconds {
                self.storm = None;
                self.calm = self.between(self.rules.calm);
            }
            return;
        }
        self.calm -= dt;
        if self.calm > 0.0 {
            return;
        }
        let radius = self.between(self.rules.radius);
        let seconds = self.between(self.rules.seconds);
        match self.place(lands, radius, wind * (DRIFT * seconds)) {
            Some(center) => {
                tracing::debug!(?center, radius, seconds, "a snowstorm gathers");
                self.storm = Some(Storm {
                    center,
                    radius,
                    age: 0.0,
                    seconds,
                });
            }
            // None of that land is left on the map: the sky is looked at again later.
            None => self.calm = self.between(self.rules.calm),
        }
    }

    /// Where a storm `radius` tiles across begins that is to go `way` from there: a tile
    /// of its land with little of other lands under it on that way.
    fn place(&mut self, lands: &LandMap, radius: f32, way: Vec2) -> Option<Vec2> {
        let own: Vec<Vec2> = (0..lands.height())
            .flat_map(|y| (0..lands.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| lands.get(x, y) == Some(self.rules.land))
            .map(|(x, y)| Vec2::new(x as f32, y as f32) + 0.5)
            .collect();
        if own.is_empty() {
            return None;
        }
        let mut best: Option<(Vec2, f32)> = None;
        for _ in 0..TRIES {
            let at = own[(self.next_random() % own.len() as u64) as usize];
            let share = [Vec2::ZERO, way * 0.5, way]
                .into_iter()
                .map(|gone| self.own_share(lands, at + gone, radius))
                .fold(1.0, f32::min);
            if best.is_none_or(|(_, before)| share > before) {
                best = Some((at, share));
            }
            if share >= OWN_GROUND {
                break;
            }
        }
        best.map(|(at, _)| at)
    }

    /// How much of the ground within `radius` tiles of `center` is the storms' land.
    fn own_share(&self, lands: &LandMap, center: Vec2, radius: f32) -> f32 {
        let reach = radius.ceil() as i32;
        let (mut own, mut all) = (0u32, 0u32);
        for y in -reach..=reach {
            for x in -reach..=reach {
                let step = Vec2::new(x as f32, y as f32);
                if step.length() > radius {
                    continue;
                }
                all += 1;
                own += u32::from(own_land(lands, center + step) == Some(self.rules.land));
            }
        }
        own as f32 / all.max(1) as f32
    }

    fn between(&mut self, [least, most]: [f32; 2]) -> f32 {
        let share = (self.next_random() >> 40) as f32 / (1u64 << 24) as f32;
        least + (most - least) * share
    }

    /// xorshift64*: plenty for the weather.
    fn next_random(&mut self) -> u64 {
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// The land at a map point, if it is on the map.
fn own_land(lands: &LandMap, at: Vec2) -> Option<usize> {
    if at.x < 0.0 || at.y < 0.0 {
        return None;
    }
    lands.get(at.x as usize, at.y as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIND: Vec2 = Vec2::X;

    /// A map whose western half is land 0 and whose eastern one is land 1.
    fn halves() -> LandMap {
        LandMap::from_points(48, 48, &[Vec2::new(12.0, 24.0), Vec2::new(36.0, 24.0)], 1.0)
    }

    fn rules() -> SnowstormRules {
        SnowstormRules {
            land: 1,
            radius: [4.0, 6.0],
            seconds: [14.0, 20.0],
            calm: [20.0, 40.0],
            flakes: 20.0,
        }
    }

    /// The storms of `seconds` seconds: when each began and ended, and where it began.
    fn watch(storms: &mut Snowstorms, lands: &LandMap, seconds: f32) -> Vec<(f32, f32, Vec2)> {
        const STEP: f32 = 0.1;
        let mut seen = Vec::new();
        let mut began: Option<(f32, Vec2)> = None;
        for step in 0..(seconds / STEP) as usize {
            let now = step as f32 * STEP;
            storms.update(STEP, lands, WIND);
            match (began, storms.storm()) {
                (None, Some(storm)) => began = Some((now, storm.center)),
                (Some((from, at)), None) => {
                    seen.push((from, now, at));
                    began = None;
                }
                _ => {}
            }
        }
        seen
    }

    #[test]
    fn storms_come_now_and_then_over_places_of_their_land() {
        let lands = halves();
        let mut storms = Snowstorms::new(rules(), 7);
        let seen = watch(&mut storms, &lands, 3600.0);
        // One about every 47 seconds.
        assert!((55..=100).contains(&seen.len()), "{}", seen.len());
        assert!(seen[0].0 <= 20.1, "the first comes sooner: {}", seen[0].0);
        for (from, to, at) in &seen {
            assert!((13.8..=20.3).contains(&(to - from)), "{from} to {to}");
            assert!(own_land(&lands, *at) == Some(1), "{at}");
        }
        for pair in seen.windows(2) {
            let calm = pair[1].0 - pair[0].1;
            assert!((19.8..=40.3).contains(&calm), "{calm}");
        }
        // Not always at the same place.
        let far = |a: &Vec2, b: &Vec2| a.distance(*b) > 8.0;
        assert!(seen.iter().any(|(_, _, at)| far(at, &seen[0].2)));
    }

    #[test]
    fn a_storm_keeps_to_its_land_where_there_is_room() {
        let lands = halves();
        let mut storms = Snowstorms::new(rules(), 11);
        let places: Vec<Vec2> = (0..40)
            .filter_map(|_| storms.place(&lands, 5.0, WIND * 5.0))
            .collect();
        let shares: Vec<f32> = places
            .iter()
            .map(|at| storms.own_share(&lands, *at, 5.0))
            .collect();
        assert_eq!(shares.len(), 40);
        let kept = shares.iter().filter(|share| **share >= OWN_GROUND).count();
        assert!(kept >= 36, "{kept} of 40: {shares:?}");
    }

    #[test]
    fn a_storm_gathers_and_dies_down_smoothly() {
        let mut storm = Storm {
            center: Vec2::ZERO,
            radius: 5.0,
            age: 0.0,
            seconds: 16.0,
        };
        assert_eq!(storm.strength(), 0.0);
        let (mut last, mut strongest) = (0.0_f32, 0.0_f32);
        for step in 1..=160 {
            storm.age = step as f32 * 0.1;
            let now = storm.strength();
            assert!((now - last).abs() < 0.04, "{last} to {now}");
            strongest = strongest.max(now);
            last = now;
        }
        assert_eq!(strongest, 1.0);
        assert!(last < 1e-3, "{last}");
    }

    #[test]
    fn a_storm_dies_down_when_its_land_is_taken() {
        let mut lands = halves();
        let mut storms = Snowstorms::new(rules(), 3);
        while storms.storm().is_none_or(|storm| storm.age < GATHERING) {
            storms.update(0.1, &lands, WIND);
        }
        let storm = storms.storm().unwrap();
        let tile = (storm.center.x as usize, storm.center.y as usize);
        assert!(lands.convert(tile, 60.0, 0).is_some());
        let strength = storm.strength();
        storms.update(0.05, &lands, WIND);
        let after = storms.storm().unwrap().strength();
        assert!((after - strength).abs() < 0.05, "not at once");
        for _ in 0..(DYING / 0.1) as usize + 2 {
            storms.update(0.1, &lands, WIND);
        }
        assert_eq!(storms.storm(), None);
        // With none of its land left, none comes.
        for _ in 0..3000 {
            storms.update(0.1, &lands, WIND);
            assert_eq!(storms.storm(), None);
        }
    }

    #[test]
    fn time_that_does_not_pass_changes_nothing() {
        let lands = halves();
        let mut storms = Snowstorms::new(rules(), 5);
        let calm = storms.calm;
        for dt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            storms.update(dt, &lands, WIND);
        }
        assert_eq!((storms.calm, storms.storm()), (calm, None));
    }
}
