//! Paths over the world map's tiles for figures to walk: every way from one tile at once
//! ([`PathMap`]), over the eight neighbours of each tile. Water and mountains cannot be
//! walked, a road is cheaper than open ground and woods and hills dearer; the caller says
//! which other tiles are closed (props placed by hand, figures) or only end a way (an
//! enemy to attack).
//!
//! The one search for the whole map, the cost of the ground and the tie broken towards
//! fewer diagonals follow Gallean's `PathMapCalculator` and `WorldMovementCosts`
//! (Apache-2.0, see licenses/GALLEAN.md).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::map::{Terrain, TerrainMap};

/// Step costs over open ground: straight and diagonal (≈ 10·√2), in whole numbers so that
/// equal paths tie exactly. They are also the movement points a step takes (see
/// [`super::turns`]).
pub const STRAIGHT: u32 = 10;
pub const DIAGONAL: u32 = 14;

/// What a straight step onto `terrain` costs: half as much on a road or a bridge, twice
/// as much in the woods and hills. `None` where nobody walks.
pub fn ground_cost(terrain: Terrain) -> Option<u32> {
    match terrain {
        Terrain::Water | Terrain::Mountains => None,
        Terrain::Road | Terrain::Bridge => Some(STRAIGHT / 2),
        Terrain::Plains | Terrain::Fields | Terrain::Village => Some(STRAIGHT),
        Terrain::Forest | Terrain::Hills => Some(2 * STRAIGHT),
    }
}

/// Whether a figure can stand on and walk over `terrain`.
pub fn walkable(terrain: Terrain) -> bool {
    ground_cost(terrain).is_some()
}

/// The eight ways from a tile, clockwise from north.
const AROUND: [(isize, isize); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// The tile beside `at` onto which one beaten from `foe` steps back: straight away from it
/// or as near to that as it can, on ground it can stand on that is not `taken`; `None` with
/// nowhere to go. (It follows Gallean's; Apache-2.0, see licenses/GALLEAN.md.)
pub fn step_back(
    map: &TerrainMap,
    at: (usize, usize),
    foe: (usize, usize),
    taken: impl Fn((usize, usize)) -> bool,
) -> Option<(usize, usize)> {
    let away = |own: usize, foe: usize| (own as isize - foe as isize).signum();
    let away = (away(at.0, foe.0), away(at.1, foe.1));
    let straight = AROUND.iter().position(|&way| way == away)?;
    [0, 7, 1, 6, 2, 5, 3, 4].into_iter().find_map(|turn| {
        let (dx, dy) = AROUND[(straight + turn) % AROUND.len()];
        let tile = (at.0.checked_add_signed(dx)?, at.1.checked_add_signed(dy)?);
        let open = map.get(tile.0, tile.1).is_some_and(walkable) && !taken(tile);
        open.then_some(tile)
    })
}

/// What a step from `from` onto its neighbour `to` costs on `map`: the ground there, by
/// [`DIAGONAL`] / [`STRAIGHT`] more across a corner (ground nobody walks counts as open).
pub fn step_cost(map: &TerrainMap, from: (usize, usize), to: (usize, usize)) -> u32 {
    let ground = map
        .get(to.0, to.1)
        .and_then(ground_cost)
        .unwrap_or(STRAIGHT);
    if is_diagonal(from, to) {
        ground * DIAGONAL / STRAIGHT
    } else {
        ground
    }
}

/// The cost of each step of `tiles` (a walk, its start first).
pub fn step_costs(map: &TerrainMap, tiles: &[(usize, usize)]) -> Vec<u32> {
    tiles
        .windows(2)
        .map(|pair| step_cost(map, pair[0], pair[1]))
        .collect()
}

fn is_diagonal(from: (usize, usize), to: (usize, usize)) -> bool {
    from.0 != to.0 && from.1 != to.1
}

/// Whether two tiles touch, sides or corners.
pub fn adjacent(a: (usize, usize), b: (usize, usize)) -> bool {
    a != b && a.0.abs_diff(b.0) <= 1 && a.1.abs_diff(b.1) <= 1
}

/// The walked tile nearest to `from` (straight-line distance; ties in reading order)
/// where nothing stands, as `taken` says; `from` itself if it is one.
pub fn nearest_free(
    map: &TerrainMap,
    from: (usize, usize),
    taken: impl Fn((usize, usize)) -> bool,
) -> Option<(usize, usize)> {
    (0..map.height())
        .flat_map(|y| (0..map.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| map.get(x, y).is_some_and(walkable) && !taken((x, y)))
        .min_by_key(|&(x, y)| x.abs_diff(from.0).pow(2) + y.abs_diff(from.1).pow(2))
}

/// What a tile is to a walk, on top of its terrain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passage {
    /// Walked over.
    Open,
    /// A way may end there, never lead through: an enemy to walk up to (the caller stops
    /// a step short).
    End,
    /// Not walked at all.
    Closed,
}

/// The cheapest ways from one tile to every other that can be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathMap {
    width: usize,
    height: usize,
    from: usize,
    /// The points to reach each tile, `u32::MAX` for those out of reach.
    cost: Vec<u32>,
    /// The tile before each one on its way.
    before: Vec<usize>,
}

impl PathMap {
    /// The ways from `from` over `map`, each tile walked as `passage` says and the
    /// terrain allows. Diagonal steps may not cut past the corner of a tile that is not
    /// open. `from` itself is never checked; off the map it leads nowhere.
    pub fn new(
        map: &TerrainMap,
        from: (usize, usize),
        passage: impl Fn((usize, usize)) -> Passage,
    ) -> Self {
        let (width, height) = (map.width(), map.height());
        let tiles = width * height;
        let mut ways = Self {
            width,
            height,
            from: from.1 * width + from.0,
            cost: vec![u32::MAX; tiles],
            before: vec![usize::MAX; tiles],
        };
        if map.get(from.0, from.1).is_none() {
            return ways;
        }
        let ground: Vec<Passage> = (0..tiles)
            .map(|index| {
                let tile = (index % width, index / width);
                if map.get(tile.0, tile.1).is_some_and(walkable) {
                    passage(tile)
                } else {
                    Passage::Closed
                }
            })
            .collect();
        // The steps across corners on each tile's way: of ways as cheap, the straighter.
        let mut diagonals = vec![u32::MAX; tiles];
        let mut settled = vec![false; tiles];
        let mut queue = BinaryHeap::new();
        ways.cost[ways.from] = 0;
        diagonals[ways.from] = 0;
        queue.push(Reverse((0, 0, ways.from)));
        while let Some(Reverse((spent, turned, index))) = queue.pop() {
            if std::mem::replace(&mut settled[index], true) {
                continue; // A cheaper way here was found after this entry was queued.
            }
            if index != ways.from && ground[index] == Passage::End {
                continue;
            }
            let tile = (index % width, index / width);
            for (dx, dy) in [
                (0, -1),
                (0, 1),
                (-1, 0),
                (1, 0),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                let step = |x: usize, d: isize, size: usize| {
                    x.checked_add_signed(d).filter(|&value| value < size)
                };
                let (Some(x), Some(y)) = (step(tile.0, dx, width), step(tile.1, dy, height)) else {
                    continue;
                };
                let next = y * width + x;
                if settled[next] || ground[next] == Passage::Closed {
                    continue;
                }
                let diagonal = is_diagonal(tile, (x, y));
                // No squeezing between two blocked tiles' corners: both sides must be
                // open.
                let sides = [tile.1 * width + x, y * width + tile.0];
                if diagonal && sides.iter().any(|&side| ground[side] != Passage::Open) {
                    continue;
                }
                let through = (
                    spent + step_cost(map, tile, (x, y)),
                    turned + u32::from(diagonal),
                );
                if through < (ways.cost[next], diagonals[next]) {
                    (ways.cost[next], diagonals[next]) = through;
                    ways.before[next] = index;
                    queue.push(Reverse((through.0, through.1, next)));
                }
            }
        }
        ways
    }

    fn index(&self, (x, y): (usize, usize)) -> Option<usize> {
        (x < self.width && y < self.height).then(|| y * self.width + x)
    }

    /// The cheapest way to `tile`, both ends included; `None` when nothing leads there.
    pub fn to(&self, tile: (usize, usize)) -> Option<Vec<(usize, usize)>> {
        let mut at = self
            .index(tile)
            .filter(|&index| self.cost[index] != u32::MAX)?;
        let mut path = vec![tile];
        while at != self.from {
            at = self.before[at];
            path.push((at % self.width, at / self.width));
        }
        path.reverse();
        Some(path)
    }

    /// The points the way to `tile` takes; `None` when nothing leads there.
    pub fn cost_to(&self, tile: (usize, usize)) -> Option<u32> {
        self.index(tile)
            .map(|index| self.cost[index])
            .filter(|&cost| cost != u32::MAX)
    }

    /// Whether a figure with `points` to spend gets to `tile` this turn, another one than
    /// it stands on: a step may begin while any points are left (see [`super::turns`]).
    pub fn within(&self, tile: (usize, usize), points: u32) -> bool {
        self.cost_to(tile).is_some()
            && self
                .index(tile)
                .filter(|&index| index != self.from)
                .is_some_and(|index| self.cost[self.before[index]] < points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_open(_: (usize, usize)) -> Passage {
        Passage::Open
    }

    #[test]
    fn the_nearest_free_tile_is_walked_and_empty() {
        let map = TerrainMap::from_rows(&["^^^.", "^^^.", "...."]);
        assert_eq!(nearest_free(&map, (3, 1), |_| false), Some((3, 1)));
        assert_eq!(nearest_free(&map, (1, 1), |_| false), Some((1, 2)));
        assert_eq!(
            nearest_free(&map, (1, 1), |tile| tile == (1, 2)),
            Some((0, 2))
        );
        assert_eq!(nearest_free(&map, (1, 1), |_| true), None);
    }

    #[test]
    fn the_beaten_step_straight_away_or_as_near_to_that_as_they_can() {
        let map = TerrainMap::from_rows(&["....", ".^..", "....", "~~~~"]);
        let open = |_| false;
        assert_eq!(step_back(&map, (2, 1), (1, 1), open), Some((3, 1)));
        assert_eq!(step_back(&map, (1, 0), (0, 0), open), Some((2, 0)));
        let taken = |tile| tile == (3, 1);
        assert_eq!(step_back(&map, (2, 1), (1, 1), taken), Some((3, 0)));
        // At the edge, before water and by a mountain: along them.
        assert_eq!(step_back(&map, (3, 0), (2, 1), open), Some((2, 0)));
        assert_eq!(step_back(&map, (1, 2), (0, 1), open), Some((2, 2)));
        assert_eq!(step_back(&map, (2, 1), (1, 1), |_| true), None);
    }

    fn way(
        map: &TerrainMap,
        from: (usize, usize),
        to: (usize, usize),
    ) -> Option<Vec<(usize, usize)>> {
        PathMap::new(map, from, all_open).to(to)
    }

    #[test]
    fn open_ground_takes_the_straightest_way() {
        let map = TerrainMap::from_rows(&["......", "......", "......"]);
        let ways = PathMap::new(&map, (0, 0), all_open);
        let path = ways.to((5, 2)).unwrap();
        assert_eq!(path.first(), Some(&(0, 0)));
        assert_eq!(path.last(), Some(&(5, 2)));
        // Two diagonal steps and three straight ones: six tiles.
        assert_eq!(path.len(), 6);
        assert!(path.windows(2).all(|pair| adjacent(pair[0], pair[1])));
        assert_eq!(ways.cost_to((5, 2)), Some(2 * DIAGONAL + 3 * STRAIGHT));
        assert_eq!(way(&map, (2, 1), (2, 1)), Some(vec![(2, 1)]));
    }

    #[test]
    fn water_and_closed_tiles_are_walked_around() {
        let map = TerrainMap::from_rows(&["..~..", "..~..", "....."]);
        let path = way(&map, (0, 0), (4, 0)).unwrap();
        assert!(
            path.iter()
                .all(|&(x, y)| map.get(x, y) != Some(Terrain::Water))
        );
        assert!(path.contains(&(2, 2)), "{path:?}");
        // The gap below the water closed too, or only an end: no way across.
        for barrier in [Passage::Closed, Passage::End] {
            let ways = PathMap::new(&map, (0, 0), |tile| {
                if tile == (2, 2) {
                    barrier
                } else {
                    Passage::Open
                }
            });
            assert_eq!(ways.to((4, 0)), None);
            assert_eq!(ways.to((2, 2)).is_some(), barrier == Passage::End);
        }
        // Water and mountains cannot be walked to; off the map is no path.
        assert_eq!(way(&map, (0, 0), (2, 0)), None);
        assert_eq!(way(&map, (0, 0), (9, 0)), None);
        assert_eq!(way(&map, (9, 0), (0, 0)), None);
        assert!(!walkable(Terrain::Mountains) && walkable(Terrain::Road));
    }

    #[test]
    fn diagonals_do_not_cut_corners() {
        // From the top left to the bottom right past a rock at the top right: the
        // diagonal between them would graze its corner.
        let map = TerrainMap::from_rows(&[".^", ".."]);
        let path = way(&map, (0, 0), (1, 1)).unwrap();
        assert_eq!(path, [(0, 0), (0, 1), (1, 1)]);
    }

    #[test]
    fn an_end_can_be_walked_up_to() {
        let map = TerrainMap::from_rows(&["....."]);
        let enemy = (4, 0);
        let ways = PathMap::new(&map, (0, 0), |tile| {
            if tile == enemy {
                Passage::End
            } else {
                Passage::Open
            }
        });
        let path = ways.to(enemy).unwrap();
        assert_eq!(path.len(), 5);
        // The tile before the enemy touches it.
        assert!(adjacent(path[path.len() - 2], enemy));
        assert!(!adjacent((0, 0), (0, 0)) && adjacent((3, 3), (4, 4)));
    }

    #[test]
    fn a_road_is_worth_a_detour_and_the_woods_are_walked_around() {
        // Straight through the woods: 4 dear steps. Along the road above: cheaper.
        let map = TerrainMap::from_rows(&["======", ".ffff.", "......"]);
        let path = way(&map, (0, 1), (5, 1)).unwrap();
        assert!(path.iter().all(|&(_, y)| y != 2), "{path:?}");
        assert!(path.iter().filter(|&&(_, y)| y == 0).count() >= 4);
        assert!(!path.contains(&(2, 1)), "{path:?}");
        assert_eq!(step_cost(&map, (0, 0), (1, 0)), STRAIGHT / 2);
        assert_eq!(step_cost(&map, (0, 0), (1, 1)), 2 * DIAGONAL);
        assert_eq!(
            step_costs(&map, &[(0, 1), (0, 0), (1, 0), (2, 1)]),
            [5, 5, 28]
        );
    }

    #[test]
    fn the_reach_is_what_this_turns_points_begin_a_step_to() {
        let map = TerrainMap::from_rows(&["......~."]);
        let ways = PathMap::new(&map, (0, 0), all_open);
        // 25 points: two steps paid in full, and a third begun.
        let reached: Vec<usize> = (0..8).filter(|&x| ways.within((x, 0), 25)).collect();
        assert_eq!(reached, [1, 2, 3]);
        // None left: nowhere. Past the water: never.
        assert!((0..8).all(|x| !ways.within((x, 0), 0)));
        assert!(!ways.within((7, 0), 1000) && ways.within((5, 0), 1000));
        assert!(!ways.within((99, 0), 1000));
    }
}
