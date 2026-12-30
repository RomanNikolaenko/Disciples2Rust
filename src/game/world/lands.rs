//! Which land every tile of the map belongs to: the truth that the ground's surfaces and
//! the props' looks follow, so that converting a tile changes its ground and its trees
//! together.
//!
//! A map's file says the land of each tile as it starts ([`LandMap::from_letters`]); after
//! that a tile changes land only when converted ([`LandMap::convert`]).
//! Where two lands meet, the ground blends across the seam between their tiles, the seam
//! strayed by a fine noise so that it never follows the grid ([`LandMap::shares`]).

use glam::Vec2;

use super::scenery::{patch_noise, smoothstep};

/// Most lands there may be.
pub const MAX_LANDS: usize = 32;
/// How far (tiles) the borders of [`LandMap::from_points`] wander from straight lines, and
/// the size of their bends: wide lobes that make a land's shape grown rather than drawn.
#[cfg(test)]
const LAND_WANDER: f32 = 4.0;
#[cfg(test)]
const LAND_WANDER_SCALE: f32 = 6.0;
/// How far (tiles) the seam between two lands strays from their tiles' edges, and the
/// size of its bays and tongues: lands meet like a shore, not along the grid.
const LAND_RAGGED: f32 = 1.1;
const LAND_RAGGED_SCALE: f32 = 1.7;

/// Tiles of the map (or texels of an image over it): columns `x0..x1`, rows `y0..y1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl TileRect {
    /// The smallest rectangle holding both.
    pub fn union(self, other: Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    /// Grown by `margin` tiles on every side, within a `width` x `height` map.
    pub fn grown(self, margin: usize, width: usize, height: usize) -> Self {
        Self {
            x0: self.x0.saturating_sub(margin),
            y0: self.y0.saturating_sub(margin),
            x1: (self.x1 + margin).min(width),
            y1: (self.y1 + margin).min(height),
        }
    }
}

/// The land of every tile, and how wide the blend between two lands is.
#[derive(Debug, Clone, PartialEq)]
pub struct LandMap {
    width: usize,
    height: usize,
    count: usize,
    /// Row by row from the north-west corner.
    tiles: Vec<u8>,
    border: f32,
}

impl LandMap {
    /// A map from its rows of letters, the north one first; `letters` are the lands', in
    /// their order. The ground blends across about `border` tiles where two lands meet.
    pub fn from_letters(rows: &[String], letters: &[char], border: f32) -> Result<Self, String> {
        let width = rows.first().map_or(0, |row| row.chars().count());
        let mut tiles = Vec::with_capacity(width * rows.len());
        for (y, row) in rows.iter().enumerate() {
            if row.chars().count() != width {
                return Err(format!("row {y} of `lands` is not {width} tiles wide"));
            }
            for (x, letter) in row.chars().enumerate() {
                let land = (letters.iter().take(MAX_LANDS))
                    .position(|&known| known == letter)
                    .ok_or_else(|| {
                        format!("no land has the letter {letter:?} (column {x}, row {y})")
                    })?;
                tiles.push(land as u8);
            }
        }
        Ok(Self {
            width,
            height: rows.len(),
            count: letters.len().clamp(1, MAX_LANDS),
            tiles,
            border: border.max(0.05),
        })
    }

    /// A `width` x `height` map all of the first of `count` lands.
    pub fn of_first(width: usize, height: usize, count: usize, border: f32) -> Self {
        Self {
            width,
            height,
            count: count.clamp(1, MAX_LANDS),
            tiles: vec![0; width * height],
            border: border.max(0.05),
        }
    }

    /// A `width` x `height` map shared out among the lands at `points` (map points): each
    /// tile to the nearest, the borders bent by wide lobes and torn by a finer noise. The
    /// ground blends across about `border` tiles where two lands meet. Without points the
    /// whole map is one land; points past [`MAX_LANDS`] are ignored.
    #[cfg(test)]
    pub fn from_points(width: usize, height: usize, points: &[Vec2], border: f32) -> Self {
        let points = &points[..points.len().min(MAX_LANDS)];
        let tiles = (0..width * height)
            .map(|index| {
                let tile = Vec2::new((index % width) as f32, (index / width) as f32) + 0.5;
                let lobes = Vec2::new(
                    patch_noise(tile / LAND_WANDER_SCALE, 500),
                    patch_noise(tile / LAND_WANDER_SCALE, 600),
                ) - Vec2::splat(0.5);
                let ragged = Vec2::new(
                    patch_noise(tile / LAND_RAGGED_SCALE, 700),
                    patch_noise(tile / LAND_RAGGED_SCALE, 800),
                ) - Vec2::splat(0.5);
                let at = tile + lobes * (2.0 * LAND_WANDER) + ragged * (2.0 * LAND_RAGGED);
                (0..points.len())
                    .min_by(|&a, &b| points[a].distance(at).total_cmp(&points[b].distance(at)))
                    .unwrap_or(0) as u8
            })
            .collect();
        Self {
            width,
            height,
            count: points.len().max(1),
            tiles,
            border: border.max(0.05),
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// How many lands there are (at least one).
    pub fn count(&self) -> usize {
        self.count
    }

    /// The land of tile (`x`, `y`), if it is on the map.
    pub fn get(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width && y < self.height).then(|| usize::from(self.tiles[y * self.width + x]))
    }

    /// Gives `land` every tile whose middle lies within `radius` tiles of tile `center`'s
    /// middle. The tiles that changed, as the rectangle around them; `None` if none did
    /// (all were that land already, or `land` or `center` is not on the map).
    pub fn convert(
        &mut self,
        center: (usize, usize),
        radius: f32,
        land: usize,
    ) -> Option<TileRect> {
        if land >= self.count || center.0 >= self.width || center.1 >= self.height {
            return None;
        }
        let reach = radius.max(0.0).floor() as usize;
        let mut changed: Option<TileRect> = None;
        let rows = center.1.saturating_sub(reach)..(center.1 + reach + 1).min(self.height);
        for y in rows {
            for x in center.0.saturating_sub(reach)..(center.0 + reach + 1).min(self.width) {
                let (dx, dy) = (x.abs_diff(center.0) as f32, y.abs_diff(center.1) as f32);
                let tile = &mut self.tiles[y * self.width + x];
                if dx * dx + dy * dy > radius * radius || usize::from(*tile) == land {
                    continue;
                }
                *tile = land as u8;
                let one = TileRect {
                    x0: x,
                    y0: y,
                    x1: x + 1,
                    y1: y + 1,
                };
                changed = Some(changed.map_or(one, |rect| rect.union(one)));
            }
        }
        changed
    }

    /// How far (tiles, whole) a tile's land shows past its edges: how much of the ground
    /// around converted tiles has to follow them.
    pub fn reach(&self) -> usize {
        (LAND_RAGGED * std::f32::consts::SQRT_2 + self.border * 0.5).ceil() as usize + 1
    }

    /// How much the ground at map point `point` belongs to each land, into `shares` (one
    /// per land; summing to 1): all to the land of its tile, and to each other land a
    /// share fading out over `border` / 2 tiles from that land's nearest tile, a blend
    /// about `border` tiles wide across the seam. The point is first strayed by a fine
    /// noise, up to about [`LAND_RAGGED`] tiles, so that the seam wanders off the tiles'
    /// edges like a shore.
    pub fn shares(&self, point: Vec2, shares: &mut [f32]) {
        let shares = &mut shares[..self.count];
        if self.count == 1 {
            shares[0] = 1.0;
            return;
        }
        let ragged = Vec2::new(
            patch_noise(point.max(Vec2::ZERO) / LAND_RAGGED_SCALE, 700),
            patch_noise(point.max(Vec2::ZERO) / LAND_RAGGED_SCALE, 800),
        ) - Vec2::splat(0.5);
        let size = Vec2::new(self.width as f32, self.height as f32);
        let at = (point + ragged * (2.0 * LAND_RAGGED)).clamp(Vec2::ZERO, size - 1e-3);
        let half = self.border * 0.5;
        let reach = half.ceil() as usize;
        // First each land's distance to the point (0 for its own tile's land).
        shares.fill(f32::INFINITY);
        let (cx, cy) = (at.x as usize, at.y as usize);
        for y in cy.saturating_sub(reach)..(cy + reach + 1).min(self.height) {
            for x in cx.saturating_sub(reach)..(cx + reach + 1).min(self.width) {
                let corner = Vec2::new(x as f32, y as f32);
                let outside = (corner - at).max(at - corner - 1.0).max(Vec2::ZERO);
                let land = usize::from(self.tiles[y * self.width + x]);
                shares[land] = shares[land].min(outside.length());
            }
        }
        let mut sum = 0.0;
        for share in shares.iter_mut() {
            *share = 1.0 - smoothstep(0.0, half, *share);
            sum += *share;
        }
        for share in shares.iter_mut() {
            *share /= sum;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_lands() -> LandMap {
        LandMap::from_points(24, 24, &[Vec2::new(6.0, 12.0), Vec2::new(18.0, 12.0)], 1.2)
    }

    #[test]
    fn tiles_go_to_the_nearest_land_along_a_wandering_border() {
        let lands = two_lands();
        assert_eq!(lands.count(), 2);
        assert_eq!(lands.get(1, 12), Some(0));
        assert_eq!(lands.get(22, 12), Some(1));
        assert_eq!(lands.get(24, 0), None);
        // The border is not a straight line down the middle.
        let crossings: Vec<usize> = (0..24)
            .map(|y| (0..24).find(|&x| lands.get(x, y) == Some(1)).unwrap_or(24))
            .collect();
        let (left, right) = (crossings.iter().min(), crossings.iter().max());
        assert!(right.unwrap() - left.unwrap() >= 2, "{crossings:?}");
        // Without points one land holds everything.
        let one = LandMap::from_points(4, 4, &[], 1.0);
        assert_eq!((one.count(), one.get(3, 3)), (1, Some(0)));
    }

    #[test]
    fn shares_follow_the_tiles_and_blend_across_the_seam() {
        let lands = two_lands();
        let mut shares = [0.0; 2];
        lands.shares(Vec2::new(1.5, 12.5), &mut shares);
        assert_eq!(shares, [1.0, 0.0]);
        let mut blended = false;
        for step in 0..24 * 8 {
            let point = Vec2::new(step as f32 / 8.0, 5.3);
            lands.shares(point, &mut shares);
            assert!((shares[0] + shares[1] - 1.0).abs() < 1e-5, "{shares:?}");
            blended |= shares[0] > 0.2 && shares[1] > 0.2;
        }
        assert!(blended, "a blend, not a cut");
        // Points off the map take its edge's land.
        lands.shares(Vec2::new(-3.0, 12.5), &mut shares);
        assert_eq!(shares, [1.0, 0.0]);
    }

    #[test]
    fn converting_changes_a_disc_of_tiles_and_says_where() {
        let mut lands = two_lands();
        let changed = lands.convert((2, 12), 2.5, 1).unwrap();
        assert_eq!(
            changed,
            TileRect {
                x0: 0,
                y0: 10,
                x1: 5,
                y1: 15
            }
        );
        assert_eq!(lands.get(2, 12), Some(1));
        assert_eq!(lands.get(4, 12), Some(1));
        // The disc's corners stay.
        assert_eq!(lands.get(4, 14), Some(0));
        // Nothing to change, an unknown land, a tile off the map.
        assert_eq!(lands.convert((2, 12), 2.5, 1), None);
        assert_eq!(lands.convert((2, 12), 2.5, 2), None);
        assert_eq!(lands.convert((30, 12), 2.5, 0), None);
        // Back, and only the tiles that changed count.
        assert_eq!(
            lands.convert((2, 12), 0.0, 0).map(|r| (r.x0, r.y0)),
            Some((2, 12))
        );
    }

    #[test]
    fn rectangles_join_grow_and_hold_points() {
        let a = TileRect {
            x0: 2,
            y0: 3,
            x1: 4,
            y1: 5,
        };
        let b = TileRect {
            x0: 6,
            y0: 1,
            x1: 7,
            y1: 2,
        };
        assert_eq!(
            a.union(b),
            TileRect {
                x0: 2,
                y0: 1,
                x1: 7,
                y1: 5
            }
        );
        assert_eq!(
            a.grown(3, 6, 6),
            TileRect {
                x0: 0,
                y0: 0,
                x1: 6,
                y1: 6
            }
        );
    }
}
