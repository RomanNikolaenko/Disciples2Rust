//! The fog of war: which tiles of the world map the player has seen.
//!
//! The map starts hidden; the land around each of the player's figures is revealed as
//! they stand and walk ([`SIGHT_RADIUS`] tiles round), and stays revealed. Hidden tiles
//! are drawn dark, enemies on them are not shown, and the player's figures do not plan
//! ways through them. The radius is a placeholder until the game's rules settle it.

/// How far a figure sees: tiles whose middles lie within this many tiles of its own.
pub const SIGHT_RADIUS: f32 = 4.5;

/// The tiles seen so far, a row after another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fog {
    width: usize,
    height: usize,
    seen: Vec<bool>,
    /// The reveal not yet shown on the GPU.
    stale: bool,
}

impl Fog {
    /// A `width` x `height` map with nothing seen.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            seen: vec![false; width * height],
            stale: true,
        }
    }

    /// A `width` x `height` map with what `rows` mark seen (see [`Self::to_rows`]):
    /// anything but `#`, and whatever lies past short or missing rows, is unseen.
    pub fn from_rows(width: usize, height: usize, rows: &[String]) -> Self {
        let mut fog = Self::new(width, height);
        for (y, row) in rows.iter().take(height).enumerate() {
            for (x, mark) in row.chars().take(width).enumerate() {
                fog.seen[y * width + x] = mark == '#';
            }
        }
        fog
    }

    /// A line a row, `#` seen and `.` not (for saves).
    pub fn to_rows(&self) -> Vec<String> {
        if self.width == 0 {
            return vec![String::new(); self.height];
        }
        self.seen
            .chunks(self.width)
            .map(|row| {
                row.iter()
                    .map(|&seen| if seen { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    /// Whether `tile` has been seen (off the map: never).
    pub fn is_seen(&self, (x, y): (usize, usize)) -> bool {
        x < self.width && y < self.height && self.seen[y * self.width + x]
    }

    /// Reveals the tiles within `radius` of `center`; true if any was hidden.
    pub fn reveal(&mut self, center: (usize, usize), radius: f32) -> bool {
        let reach = radius.max(0.0).floor() as usize;
        let mut revealed = false;
        let rows = center.1.saturating_sub(reach)..(center.1 + reach + 1).min(self.height);
        for y in rows {
            let columns = center.0.saturating_sub(reach)..(center.0 + reach + 1).min(self.width);
            for x in columns {
                let dx = x as f32 - center.0 as f32;
                let dy = y as f32 - center.1 as f32;
                let seen = &mut self.seen[y * self.width + x];
                if !*seen && dx * dx + dy * dy <= radius * radius {
                    *seen = true;
                    revealed = true;
                }
            }
        }
        self.stale |= revealed;
        revealed
    }

    /// One byte a tile for the GPU (255 seen, 0 hidden), if it changed since the last
    /// call.
    pub fn take_changes(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.stale) {
            return None;
        }
        Some(
            self.seen
                .iter()
                .map(|&seen| if seen { 255 } else { 0 })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_starts_hidden_and_figures_reveal_a_round_patch() {
        let mut fog = Fog::new(20, 10);
        assert!(!fog.is_seen((5, 5)));
        assert!(fog.reveal((5, 5), 2.5));
        assert!(fog.is_seen((5, 5)) && fog.is_seen((7, 5)) && fog.is_seen((6, 7)));
        // Round, not square: the corner two tiles across and down is too far.
        assert!(!fog.is_seen((7, 7)));
        assert!(!fog.is_seen((8, 5)));
        // Seen stays seen; seeing it again reveals nothing new.
        assert!(!fog.reveal((5, 5), 2.5));
        assert!(fog.reveal((6, 5), 2.5));
        assert!(fog.is_seen((8, 5)));
        // Off the map is never seen, and the edges clip the patch.
        assert!(!fog.is_seen((20, 0)));
        assert!(fog.reveal((0, 0), 1.0));
        assert!(fog.reveal((19, 9), 3.0));
        assert!(fog.is_seen((19, 9)) && fog.is_seen((17, 9)));
    }

    #[test]
    fn what_was_seen_reads_back_from_rows() {
        let mut fog = Fog::new(4, 3);
        fog.reveal((1, 1), 1.0);
        let rows = fog.to_rows();
        assert_eq!(rows, [".#..", "###.", ".#.."]);
        let mut back = Fog::from_rows(4, 3, &rows);
        assert_eq!(back.to_rows(), rows);
        // Read back, it still goes to the GPU once.
        assert!(back.take_changes().is_some());
        // Short, long, missing and odd rows: only `#` within the map counts.
        let odd = Fog::from_rows(4, 3, &["##".into(), "x#####".into()]);
        assert_eq!(odd.to_rows(), ["##..", ".###", "...."]);
    }

    #[test]
    fn changes_go_to_the_gpu_once() {
        let mut fog = Fog::new(3, 2);
        // The first upload covers the whole hidden map.
        assert_eq!(fog.take_changes(), Some(vec![0; 6]));
        assert_eq!(fog.take_changes(), None);
        fog.reveal((0, 1), 0.0);
        assert_eq!(fog.take_changes(), Some(vec![0, 0, 0, 255, 0, 0]));
        fog.reveal((0, 1), 0.0);
        assert_eq!(fog.take_changes(), None, "nothing new");
    }
}
