// SPDX-License-Identifier: GPL-3.0-or-later

//! The grid all four games have: triangles with equal sides. Every row begins half a field
//! further left than the one above, so node (c, r) stands at x = c - r/2 fields and has the
//! neighbours (c±1, r), (c, r±1) and ±(1, 1).

use std::collections::BTreeMap;

/// Height of a triangle whose sides are 1.
pub const DEEP: f32 = 0.866_025_4;

/// Steps to the six neighbours, clockwise from the east.
pub const AROUND: [(i32, i32); 6] = [(1, 0), (1, 1), (0, 1), (-1, 0), (-1, -1), (0, -1)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub columns: i32,
    pub rows: i32,
    /// From node to node in the world
    pub field: f32,
    /// Does the map begin again beyond its edge? Then: by how many columns one is further right
    /// after going round from the top to the bottom
    pub round: Option<i32>,
}

/// Some columns and rows, the last ones, too. They may lie beyond the edge of a map that goes round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub from: [i32; 2],
    pub to: [i32; 2],
}

impl Area {
    pub fn further(self, by: i32) -> Area {
        Area { from: self.from.map(|n| n - by), to: self.to.map(|n| n + by) }
    }

    /// The same with so many times as many columns and rows.
    pub fn finer(self, times: i32) -> Area {
        Area { from: self.from.map(|n| n * times), to: self.to.map(|n| n * times) }
    }

    /// Goes on until its edges can be divided by `by`, but stays within so many columns and rows.
    pub fn even(self, by: i32, most: [i32; 2]) -> Area {
        Area {
            from: self.from.map(|n| n.div_euclid(by) * by),
            to: std::array::from_fn(|i| ((self.to[i] + by - 1).div_euclid(by) * by).min(most[i] - 1)),
        }
    }

    pub fn size(&self) -> [i32; 2] {
        std::array::from_fn(|i| (self.to[i] - self.from[i] + 1).max(0))
    }

    /// All its places, row by row.
    pub fn all(self) -> impl Iterator<Item = (i32, i32)> {
        (self.from[1]..=self.to[1]).flat_map(move |r| (self.from[0]..=self.to[0]).map(move |c| (c, r)))
    }

    pub fn has(&self, (column, row): (i32, i32)) -> bool {
        (self.from[0]..=self.to[0]).contains(&column) && (self.from[1]..=self.to[1]).contains(&row)
    }

    /// Cut into two along its longer side.
    pub fn halves(self) -> [Area; 2] {
        let along = usize::from(self.size()[1] > self.size()[0]);
        let middle = (self.from[along] + self.to[along]).div_euclid(2);
        let (mut a, mut b) = (self, self);
        (a.to[along], b.from[along]) = (middle, middle + 1);
        [a, b]
    }

    /// Both, with what is between them.
    pub fn with(self, other: Area) -> Area {
        Area {
            from: std::array::from_fn(|i| self.from[i].min(other.from[i])),
            to: std::array::from_fn(|i| self.to[i].max(other.to[i])),
        }
    }

    /// Makes one of those that are close to each other.
    pub fn gather(areas: impl IntoIterator<Item = Area>) -> Vec<Area> {
        /// More than so many are not compared one by one
        const MANY: usize = 200;
        /// Instead what begins in the same square of so many places each way becomes one
        const SQUARE: i32 = 8;
        let much = |area: &Area| area.size().iter().map(|n| i64::from(*n)).product::<i64>();
        let mut areas: Vec<Area> = areas.into_iter().collect();
        if areas.len() > MANY {
            let mut squares: BTreeMap<([i32; 2], bool), Area> = BTreeMap::new();
            for area in &areas {
                // (a large one would take in all that is around the small ones)
                let large = area.size().iter().any(|n| *n > SQUARE);
                let square = squares.entry((area.from.map(|n| n.div_euclid(SQUARE)), large)).or_insert(*area);
                *square = square.with(*area);
            }
            areas = squares.into_values().collect();
            if areas.len() > MANY {
                return areas;
            }
        }
        let mut all: Vec<Area> = Vec::new();
        for mut area in areas {
            while let Some(i) = all.iter().position(|a| much(&a.with(area)) <= (much(a) + much(&area)) * 5 / 4) {
                area = area.with(all.swap_remove(i));
            }
            all.push(area);
        }
        all
    }
}

/// A place in a triangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The corners, not yet brought back into the map
    pub corners: [(i32, i32); 3],
    /// How near each is; together 1
    pub near: [f32; 3],
    /// 0: the triangle that stands below its node, 1: the one that hangs to the right of it
    pub half: usize,
}

impl Shape {
    pub fn nodes(&self) -> usize {
        (self.columns * self.rows) as usize
    }

    /// Number of a node; beyond an edge the one on the other side, or the last one before it.
    pub fn index(&self, (column, row): (i32, i32)) -> usize {
        let (c, r) = match self.round {
            // (nearly all are there, and dividing takes long)
            Some(_) if (0..self.columns).contains(&column) && (0..self.rows).contains(&row) => (column, row),
            Some(skew) => {
                let rounds = row.div_euclid(self.rows);
                ((column - rounds * skew).rem_euclid(self.columns), row.rem_euclid(self.rows))
            }
            None => (column.clamp(0, self.columns - 1), row.clamp(0, self.rows - 1)),
        };
        (r * self.columns + c) as usize
    }

    /// Is there such a node?
    pub fn on(&self, (column, row): (i32, i32)) -> bool {
        self.round.is_some() || (0..self.columns).contains(&column) && (0..self.rows).contains(&row)
    }

    /// Where a node is in the world: x and z.
    pub fn place(&self, (column, row): (i32, i32)) -> [f32; 2] {
        self.at(column as f32, row as f32)
    }

    pub fn at(&self, column: f32, row: f32) -> [f32; 2] {
        [(column - row / 2.0) * self.field, row * DEEP * self.field]
    }

    /// Column and row of a place in the world.
    pub fn grid(&self, x: f32, z: f32) -> [f32; 2] {
        let row = z / (DEEP * self.field);
        [x / self.field + row / 2.0, row]
    }

    pub fn spot(&self, column: f32, row: f32) -> Spot {
        let (c, r) = (column.floor(), row.floor());
        let (u, v) = (column - c, row - r);
        let (c, r) = (c as i32, r as i32);
        if v > u {
            Spot { corners: [(c, r), (c, r + 1), (c + 1, r + 1)], near: [1.0 - v, v - u, u], half: 0 }
        } else {
            Spot { corners: [(c, r), (c + 1, r + 1), (c + 1, r)], near: [1.0 - u, v, u - v], half: 1 }
        }
    }

    /// The same map with `times` as many nodes each way.
    pub fn finer(&self, times: i32) -> Shape {
        Shape {
            columns: self.columns * times,
            rows: self.rows * times,
            field: self.field / times as f32,
            round: self.round.map(|skew| skew * times),
        }
    }

    /// Where on the map itself all of this area is.
    pub fn pieces(&self, area: Area) -> Vec<Area> {
        let Some(skew) = self.round else {
            let most = [self.columns - 1, self.rows - 1];
            let on = Area { from: area.from.map(|n| n.max(0)), to: std::array::from_fn(|i| area.to[i].min(most[i])) };
            return if on.size().contains(&0) { Vec::new() } else { vec![on] };
        };
        if area.size()[1] > self.rows {
            // (more than once round: nothing is to be there twice)
            return vec![Area { from: [0; 2], to: [self.columns - 1, self.rows - 1] }];
        }
        let mut pieces = Vec::new();
        let wide = area.size()[0].min(self.columns);
        let last = area.to[1];
        let mut row = area.from[1];
        while row <= last && wide > 0 {
            let rounds = row.div_euclid(self.rows);
            let end = last.min((rounds + 1) * self.rows - 1);
            let rows = [row, end].map(|r| r - rounds * self.rows);
            let from = (area.from[0] - rounds * skew).rem_euclid(self.columns);
            let piece = |from, to| Area { from: [from, rows[0]], to: [to, rows[1]] };
            pieces.push(piece(from, (from + wide).min(self.columns) - 1));
            if from + wide > self.columns {
                pieces.push(piece(0, from + wide - self.columns - 1));
            }
            row = end + 1;
        }
        pieces
    }

    /// The shortest way from one place in the world to another, also beyond the edge of a map that goes round.
    pub fn way(&self, from: [f32; 2], to: [f32; 2]) -> [f32; 2] {
        let way = [to[0] - from[0], to[1] - from[1]];
        let Some([right, down]) = self.again() else { return way };
        let rows = (way[1] / down[1]).round();
        let way = [way[0] - rows * down[0], way[1] - rows * down[1]];
        [way[0] - (way[0] / right[0]).round() * right[0], way[1]]
    }

    /// So far away is the same place again, in the direction where that is nearest. Without end for a map with an edge.
    pub fn until_again(&self) -> f32 {
        let far = |[right, down]: [[f32; 2]; 2]| right[0].hypot(right[1]).min(down[0].hypot(down[1]));
        self.again().map_or(f32::INFINITY, far)
    }

    /// How far the map is moved to be seen again beyond its edge: once to the right, once down.
    pub fn again(&self) -> Option<[[f32; 2]; 2]> {
        let skew = self.round?;
        Some([self.place((self.columns, 0)), self.place((skew, self.rows))])
    }
}

/// Always the same number from 0 to 1.
pub fn chance(seed: u32) -> f32 {
    let mut n = seed.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    for _ in 0..2 {
        n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
        n ^= n >> 12;
    }
    (n & 0xFFFF) as f32 / 65535.0
}

/// Soft hills from -1 to 1, `times` as fine as the grid; goes round where the map does.
pub fn hills(shape: &Shape, column: f32, row: f32, times: i32) -> f32 {
    let fine = shape.finer(times);
    let spot = fine.spot(column * times as f32, row * times as f32);
    let soft = spot.near.map(|n| n * n * (3.0 - 2.0 * n));
    let value = |corner| chance(fine.index(corner) as u32 + times as u32 * 7919) * 2.0 - 1.0;
    let sum: f32 = spot.corners.into_iter().zip(soft).map(|(c, s)| value(c) * s).sum();
    sum / soft.iter().sum::<f32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUND: Shape = Shape { columns: 8, rows: 6, field: 2.0, round: Some(3) };

    #[test]
    fn every_neighbour_is_one_field_away() {
        for step in AROUND {
            let [x, z] = ROUND.place(step);
            assert!((x.hypot(z) - 2.0).abs() < 1e-5);
        }
    }

    #[test]
    fn goes_round() {
        let [right, down] = ROUND.again().unwrap();
        assert_eq!(right, [16.0, 0.0]);
        // Six rows down is three fields to the left, and the map begins three columns further right
        assert!(down[0].abs() < 1e-5);
        assert_eq!(ROUND.index((3 + 2, 6 + 1)), ROUND.index((2, 1)));
        assert_eq!(ROUND.index((-1, 0)), 7);
        let flat = Shape { round: None, ..ROUND };
        assert_eq!(flat.index((-1, 9)), flat.index((0, 5)));
        assert_eq!(flat.again(), None);
    }

    #[test]
    fn pieces_cover_an_area() {
        for shape in [ROUND, Shape { round: None, ..ROUND }] {
            for area in [([-2, -3], [3, 1]), ([6, 4], [9, 14]), ([1, 1], [2, 2]), ([-30, 2], [30, 3])] {
                let area = Area { from: area.0, to: area.1 };
                let on = |(c, r): (i32, i32)| shape.round.is_some() || (0..8).contains(&c) && (0..6).contains(&r);
                let wanted: std::collections::BTreeSet<_> = area.all().filter(|n| on(*n)).map(|n| shape.index(n)).collect();
                let mut found: Vec<_> = shape.pieces(area).into_iter().flat_map(Area::all).collect();
                assert!(found.iter().all(|(c, r)| (0..8).contains(c) && (0..6).contains(r)));
                found.sort();
                let found: Vec<_> = found.into_iter().map(|n| shape.index(n)).collect();
                let once: std::collections::BTreeSet<_> = found.iter().copied().collect();
                assert!(once.len() == found.len() && wanted.is_subset(&once), "{area:?}");
                // (one that is higher than the map is all of it)
                assert!(area.size()[1] > 6 || once == wanted, "{area:?}");
            }
        }
    }

    #[test]
    fn the_shortest_way_goes_round() {
        let [right, down] = ROUND.again().unwrap();
        for (i, j) in [(0.0, 0.0), (1.0, 0.0), (-2.0, 1.0), (3.0, -1.0)] {
            let to = [1.0 + 2.0 + right[0] * i + down[0] * j, 1.0 - 1.5 + right[1] * i + down[1] * j];
            let way = ROUND.way([1.0, 1.0], to);
            assert!((way[0] - 2.0).abs() < 1e-3 && (way[1] + 1.5).abs() < 1e-3);
        }
        assert_eq!(Shape { round: None, ..ROUND }.way([1.0, 1.0], [90.0, 2.0]), [89.0, 1.0]);
    }

    #[test]
    fn close_areas_become_one() {
        let area = |c: i32, r: i32| Area { from: [c, r], to: [c + 4, r + 4] };
        assert_eq!(Area::gather([area(0, 0), area(50, 0), area(1, 1), area(51, 1), area(0, 1)]).len(), 2);
        // Half a map at once: few are left, and no place is forgotten
        let all: Vec<_> = (0..200).flat_map(|c| (0..100).map(move |r| area(c, r))).chain([Area { from: [-9, 50], to: [300, 52] }]).collect();
        let few = Area::gather(all.iter().copied());
        assert!(few.len() < 500, "{}", few.len());
        assert!(few.iter().map(|a| a.size()[0] * a.size()[1]).sum::<i32>() < 3 * 200 * 100);
        assert!(all.iter().all(|a| few.iter().any(|f| f.with(*a) == *f)));
    }

    #[test]
    fn a_spot_is_where_its_corners_say() {
        for (c, r) in [(1.2, 3.7), (1.7, 3.2), (-0.4, -2.9), (2.0, 2.0)] {
            let spot = ROUND.spot(c, r);
            assert!(spot.near.iter().all(|n| *n >= 0.0));
            assert!((spot.near.iter().sum::<f32>() - 1.0).abs() < 1e-5);
            let of = |i: usize| -> f32 {
                let places = spot.corners.map(|c| ROUND.place(c)[i]);
                places.iter().zip(spot.near).map(|(p, n)| p * n).sum()
            };
            let [x, z] = ROUND.at(c, r);
            assert!((of(0) - x).abs() < 1e-4 && (of(1) - z).abs() < 1e-4);
            let [column, row] = ROUND.grid(x, z);
            assert!((column - c).abs() < 1e-4 && (row - r).abs() < 1e-4);
        }
    }

    #[test]
    fn hills_go_round_too() {
        for (c, r) in [(0.3, 0.9), (5.5, 2.25)] {
            let there = hills(&ROUND, c + 3.0 + 8.0, r + 6.0, 4);
            assert!((hills(&ROUND, c, r, 4) - there).abs() < 1e-3);
        }
    }
}
