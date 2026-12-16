//! Paths over the world map's tiles for figures to walk: A* over the eight neighbours of
//! each tile. Water and mountains cannot be walked; the caller says which other tiles
//! are taken (figures, props placed by hand).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::map::{Terrain, TerrainMap};

/// Step costs: straight and diagonal (≈ 10·√2), in whole numbers so that equal paths
/// tie exactly. They are also the movement points a step takes (see [`super::turns`]).
pub const STRAIGHT: u32 = 10;
pub const DIAGONAL: u32 = 14;

/// What a step between neighbouring tiles costs: [`DIAGONAL`] across a corner,
/// [`STRAIGHT`] otherwise.
pub fn step_cost(from: (usize, usize), to: (usize, usize)) -> u32 {
    if from.0 != to.0 && from.1 != to.1 {
        DIAGONAL
    } else {
        STRAIGHT
    }
}

/// Whether a figure can stand on and walk over `terrain`.
pub fn walkable(terrain: Terrain) -> bool {
    !matches!(terrain, Terrain::Water | Terrain::Mountains)
}

/// The shortest walk from `from` to `to`, both included, over walkable tiles that are
/// not `taken`. Diagonal steps may not cut past the corner of a tile that cannot be
/// walked. `to` itself may be taken (an enemy to walk up to: the caller stops a step
/// short); `from` is never checked. `None` when `to` cannot be reached or is off the
/// map or not walkable.
pub fn find_path(
    map: &TerrainMap,
    from: (usize, usize),
    to: (usize, usize),
    taken: &dyn Fn((usize, usize)) -> bool,
) -> Option<Vec<(usize, usize)>> {
    let (width, height) = (map.width(), map.height());
    let index = |(x, y): (usize, usize)| y * width + x;
    map.get(from.0, from.1)?;
    if !map.get(to.0, to.1).is_some_and(walkable) {
        return None;
    }
    if from == to {
        return Some(vec![from]);
    }
    let open = |tile: (usize, usize)| {
        tile == to || (map.get(tile.0, tile.1).is_some_and(walkable) && !taken(tile))
    };
    let estimate = |(x, y): (usize, usize)| {
        let (dx, dy) = (x.abs_diff(to.0) as u32, y.abs_diff(to.1) as u32);
        STRAIGHT * dx.max(dy) + (DIAGONAL - STRAIGHT) * dx.min(dy)
    };
    let mut cost = vec![u32::MAX; width * height];
    let mut came_from = vec![usize::MAX; width * height];
    let mut queue = BinaryHeap::new();
    cost[index(from)] = 0;
    queue.push(Reverse((estimate(from), 0u32, from)));
    while let Some(Reverse((_, spent, tile))) = queue.pop() {
        if tile == to {
            let mut path = vec![to];
            let mut at = index(to);
            while at != index(from) {
                at = came_from[at];
                path.push((at % width, at / width));
            }
            path.reverse();
            return Some(path);
        }
        if spent > cost[index(tile)] {
            continue; // A cheaper way here was found after this entry was queued.
        }
        for (dx, dy) in [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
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
            let next = (x, y);
            if !open(next) {
                continue;
            }
            let diagonal = dx != 0 && dy != 0;
            // No squeezing between two blocked tiles' corners: both sides must be open
            // (the goal counts as open only as the goal).
            let side_open = |side: (usize, usize)| {
                side != to && map.get(side.0, side.1).is_some_and(walkable) && !taken(side)
            };
            if diagonal && !(side_open((x, tile.1)) && side_open((tile.0, y))) {
                continue;
            }
            let through = spent + if diagonal { DIAGONAL } else { STRAIGHT };
            if through < cost[index(next)] {
                cost[index(next)] = through;
                came_from[index(next)] = index(tile);
                queue.push(Reverse((through + estimate(next), through, next)));
            }
        }
    }
    None
}

/// Whether two tiles touch, sides or corners.
pub fn adjacent(a: (usize, usize), b: (usize, usize)) -> bool {
    a != b && a.0.abs_diff(b.0) <= 1 && a.1.abs_diff(b.1) <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing_taken(_: (usize, usize)) -> bool {
        false
    }

    #[test]
    fn open_ground_takes_the_straightest_way() {
        let map = TerrainMap::from_rows(&["......", "......", "......"]);
        let path = find_path(&map, (0, 0), (5, 2), &nothing_taken).unwrap();
        assert_eq!(path.first(), Some(&(0, 0)));
        assert_eq!(path.last(), Some(&(5, 2)));
        // Two diagonal steps and three straight ones: six tiles.
        assert_eq!(path.len(), 6);
        assert!(path.windows(2).all(|pair| adjacent(pair[0], pair[1])));
        assert_eq!(
            find_path(&map, (2, 1), (2, 1), &nothing_taken),
            Some(vec![(2, 1)])
        );
    }

    #[test]
    fn water_and_taken_tiles_are_walked_around() {
        let map = TerrainMap::from_rows(&["..~..", "..~..", "....."]);
        let path = find_path(&map, (0, 0), (4, 0), &nothing_taken).unwrap();
        assert!(
            path.iter()
                .all(|&(x, y)| map.get(x, y) != Some(Terrain::Water))
        );
        assert!(path.contains(&(2, 2)), "{path:?}");
        // The gap below the water taken too: no way across.
        let taken = |tile: (usize, usize)| tile == (2, 2);
        assert_eq!(find_path(&map, (0, 0), (4, 0), &taken), None);
        // Water and mountains cannot be walked to; off the map is no path.
        assert_eq!(find_path(&map, (0, 0), (2, 0), &nothing_taken), None);
        assert_eq!(find_path(&map, (0, 0), (9, 0), &nothing_taken), None);
        assert!(!walkable(Terrain::Mountains) && walkable(Terrain::Road));
    }

    #[test]
    fn diagonals_do_not_cut_corners() {
        // From the top left to the bottom right past a rock at the top right: the
        // diagonal between them would graze its corner.
        let map = TerrainMap::from_rows(&[".^", ".."]);
        let path = find_path(&map, (0, 0), (1, 1), &nothing_taken).unwrap();
        assert_eq!(path, [(0, 0), (0, 1), (1, 1)]);
    }

    #[test]
    fn a_taken_goal_can_be_walked_up_to() {
        let map = TerrainMap::from_rows(&["....."]);
        let enemy = (4, 0);
        let taken = |tile: (usize, usize)| tile == enemy;
        let path = find_path(&map, (0, 0), enemy, &taken).unwrap();
        assert_eq!(path.len(), 5);
        // The tile before the enemy touches it.
        assert!(adjacent(path[path.len() - 2], enemy));
        assert!(!adjacent((0, 0), (0, 0)) && adjacent((3, 3), (4, 4)));
    }
}
