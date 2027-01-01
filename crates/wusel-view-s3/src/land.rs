// SPDX-License-Identifier: GPL-3.0-or-later

//! What changed on the land since the last frame, and what follows from it.

use crate::{
    grid::to_land,
    scene::{Land, NOBODY, VISIBLE, is_deep, is_water},
};
use wusel_formats_s3::contents::Landscape;

/// A copy of the land as it was drawn last.
#[derive(Default)]
pub struct Tracker {
    width: u32,
    height: u32,
    version: u64,
    /// Height and visibility per point, as the ground shader wants them.
    points: Vec<[u8; 2]>,
    /// As it was given, and as it is drawn: see [`by_depth`].
    given: Vec<Landscape>,
    landscape: Vec<Landscape>,
    owner: Vec<u8>,
    borders: Vec<Vec<u16>>,
    waves: Vec<Vec<u16>>,
    row_top: Vec<u8>,
    step: f32,
}

/// What [`Tracker::update`] found.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// Another map: everything is new and the lists below are empty.
    pub all: bool,
    /// Rows with new heights or light.
    pub rows: Option<std::ops::Range<u32>>,
    /// Points with another landscape.
    pub landscape: Vec<(u16, u16)>,
    /// Where in `rows`: the row, its first and last changed point, and how high the row was or is.
    pub spans: Vec<(u32, [u32; 2], u8)>,
}

impl Changes {
    /// The rectangles of the land (left, top, right, bottom in its pixels) that look different now.
    pub fn areas<'a>(&'a self, land: &'a Tracker) -> impl Iterator<Item = [f32; 4]> + 'a {
        let points = self.landscape.iter().map(|&(x, y)| (u32::from(y), [u32::from(x); 2], 0));
        self.spans.iter().copied().chain(points).map(|(y, [first, last], lift)| {
            // the light of a point comes from the rows beside it, and its triangles reach one further
            let rows = y.saturating_sub(2)..y + 3;
            let lift = land.top_of(rows.start as usize..rows.end as usize).max(f32::from(lift) * land.step);
            let [left, bottom] = to_land(first as f32 - 2.0, rows.end as f32, 0.0);
            let [right, top] = to_land(last as f32 + 3.0, rows.start as f32, lift);
            [left - 1.0, top - 1.0, right + 1.0, bottom + 1.0]
        })
    }
}

impl Tracker {
    pub fn points(&self) -> &[[u8; 2]] {
        &self.points
    }

    /// What is drawn: the water is as deep as it is far from the shore.
    pub fn landscape(&self) -> &[Landscape] {
        &self.landscape
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Columns with a border post in a row, from left to right.
    pub fn borders(&self, y: i32) -> &[u16] {
        self.borders.get(y as usize).map_or(&[], |row| row)
    }

    /// Columns with glitter on the water in a row, from left to right.
    pub fn waves(&self, y: i32) -> &[u16] {
        self.waves.get(y as usize).map_or(&[], |row| row)
    }

    /// Land pixels per step of height.
    pub fn step(&self) -> f32 {
        self.step
    }

    /// Land pixels by which the highest point is lifted.
    pub fn highest(&self) -> f32 {
        self.top_of(0..self.row_top.len())
    }

    /// The same for some rows.
    pub fn top_of(&self, rows: std::ops::Range<usize>) -> f32 {
        let rows = rows.start.min(self.row_top.len())..rows.end.min(self.row_top.len());
        self.row_top[rows].iter().copied().max().unwrap_or(0) as f32 * self.step
    }

    /// Compares the land with the copy and brings the copy up to date.
    pub fn update(&mut self, land: &Land) -> Changes {
        let mut changes = Changes::default();
        if !land.is_valid() {
            if self.width != 0 {
                *self = Self::default();
                changes.all = true;
            }
            return changes;
        }
        if (self.width, self.height) != (land.width, land.height) {
            let count = land.heights.len();
            *self = Self {
                width: land.width,
                height: land.height,
                version: 0,
                points: vec![[0; 2]; count],
                given: land.landscape.clone(),
                landscape: by_depth(&land.landscape, land.width as usize),
                owner: vec![NOBODY; count],
                borders: vec![Vec::new(); land.height as usize],
                waves: vec![Vec::new(); land.height as usize],
                row_top: vec![0; land.height as usize],
                step: 0.0,
            };
            changes.all = true;
        } else if land.version != 0 && land.version == self.version {
            return changes;
        }
        self.version = land.version;
        self.step = land.height_step;
        let width = land.width as usize;
        let mut dirty = vec![changes.all; land.height as usize];
        if differs(&self.given, land.landscape.iter().copied()) {
            self.given.copy_from_slice(&land.landscape);
            let new = by_depth(&self.given, width);
            for (i, (old, new)) in self.landscape.iter_mut().zip(new).enumerate() {
                if *old != new {
                    *old = new;
                    dirty[i / width] = true;
                    changes.landscape.push(((i % width) as u16, (i / width) as u16));
                }
            }
        }
        for y in 0..land.height as usize {
            let row = y * width..(y + 1) * width;
            let heights = &land.heights[row.clone()];
            let fog = land.light.get(row.clone()).or_else(|| land.fog.get(row.clone()));
            let points = &mut self.points[row.clone()];
            let seen = |x: usize| fog.map_or(VISIBLE, |f| f[x].min(VISIBLE));
            let changed = match fog {
                Some(fog) => {
                    let new = heights.iter().zip(fog).map(|(&h, &f)| [h, f.min(VISIBLE)]);
                    differs(points, new)
                }
                None => differs(points, heights.iter().map(|&h| [h, VISIBLE])),
            };
            if changed {
                let mut span = None;
                for (x, point) in points.iter_mut().enumerate() {
                    let new = [heights[x], seen(x)];
                    if *point != new {
                        let [_, last] = span.get_or_insert([x as u32; 2]);
                        *last = x as u32;
                    }
                    *point = new;
                }
                let top = heights.iter().copied().max().unwrap_or(0);
                let before = std::mem::replace(&mut self.row_top[y], top);
                changes.spans.extend(span.map(|s| (y as u32, s, before.max(top))));
                let y = y as u32;
                let rows = changes.rows.get_or_insert(y..y + 1);
                rows.end = y + 1;
            }
            if let Some(owner) = land.owner.get(row.clone()) {
                let old = &mut self.owner[row];
                if owner != old {
                    old.copy_from_slice(owner);
                    dirty[y] = true;
                }
            } else if differs(&self.owner[row.clone()], std::iter::repeat_n(NOBODY, width)) {
                self.owner[row].fill(NOBODY);
                dirty[y] = true;
            }
        }
        for y in 0..land.height as usize {
            // borders look one row around, glitter four rows down
            let near = y.saturating_sub(1)..(y + 5).min(dirty.len());
            if dirty[near].contains(&true) {
                self.find_in_row(land, y as i32);
            }
        }
        if changes.all {
            changes.rows = None;
            changes.landscape.clear();
            changes.spans.clear();
        }
        changes
    }

    fn find_in_row(&mut self, land: &Land, y: i32) {
        let columns = 0..land.width as i32;
        let border = &mut self.borders[y as usize];
        border.clear();
        border.extend(columns.clone().filter(|&x| land.is_border(x, y)).map(|x| x as u16));
        let waves = &mut self.waves[y as usize];
        waves.clear();
        if y % 4 == 0 {
            // A patch of glitter covers four columns and the four rows below
            // its point. It is away from the shore and from the map's black
            // edge; the places were seen in screenshots of the original.
            let (right, end) = (land.width as i32 - 2, land.height as i32 - 2);
            let water = |&(x, y): &(i32, i32)| {
                let inside = x > 1 && y > 1 && x < right && y < end;
                inside && land.landscape(x, y).is_some_and(is_water)
            };
            let open = |x: i32| {
                [(x - 2, y), (x + 2, y), (x, y + 4), (x + 4, y + 4)].iter().all(water)
                    && is_deep(self.landscape[(y + 2) as usize * land.width as usize + (x + 1) as usize])
            };
            let place = |x: &i32| (x + y / 2) % 4 == 2 && open(*x);
            waves.extend(columns.filter(place).map(|x| x as u16));
        }
    }
}

/// The original does not show the depths that are in the map: every point of water is as deep as it is
/// far from the nearest land, step by step down to the deepest (measured at 2700 places of Septimus:
/// 98 % have the pictures of this rule, 61 % those of the map). Maps have much more of the shallowest
/// water, whose small picture then repeats all over the place.
fn by_depth(given: &[Landscape], width: usize) -> Vec<Landscape> {
    use Landscape::*;
    const DEPTHS: [Landscape; 8] = [Water1, Water2, Water3, Water4, Water5, Water6, Water7, Water8];
    let far = DEPTHS.len() as u8;
    let mut steps: Vec<u8> = given.iter().map(|&l| if is_water(l) { far } else { 0 }).collect();
    // there and back: each point has three of its six neighbours before it and three behind it
    for i in 0..steps.len() {
        let (left, above) = (i % width > 0, i >= width);
        let near = [(left, 1), (above, width), (left && above, width + 1)];
        let near = near.into_iter().filter(|n| n.0).map(|n| steps[i - n.1] + 1).min();
        steps[i] = steps[i].min(near.unwrap_or(far));
    }
    for i in (0..steps.len()).rev() {
        let (right, below) = (i % width + 1 < width, i + width < steps.len());
        let near = [(right, 1), (below, width), (right && below, width + 1)];
        let near = near.into_iter().filter(|n| n.0).map(|n| steps[i + n.1] + 1).min();
        steps[i] = steps[i].min(near.unwrap_or(far));
    }
    given.iter().zip(steps).map(|(&l, s)| if s == 0 { l } else { DEPTHS[usize::from(s) - 1] }).collect()
}

/// Whether two rows differ. It always looks at the whole row: without a way
/// out the compiler makes it compare many points at a time.
fn differs<T: PartialEq + Copy>(old: &[T], new: impl Iterator<Item = T>) -> bool {
    old.iter().zip(new).fold(false, |found, (&a, b)| found | (a != b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_changed() {
        let mut land = Land::new(16, 16);
        let mut tracker = Tracker::default();
        assert!(tracker.update(&land).all);
        assert_eq!(tracker.update(&land), Changes::default());
        land.heights[5 * 16 + 3] = 9;
        land.landscape[7 * 16 + 1] = Landscape::Road;
        let changes = tracker.update(&land);
        assert_eq!(changes.rows, Some(5..6));
        assert_eq!(changes.landscape, [(1, 7)]);
        assert_eq!(changes.spans, [(5, [3, 3], 9)]);
        let areas: Vec<_> = changes.areas(&tracker).collect();
        let [x, y] = to_land(3.0, 5.0, 18.0);
        assert!(areas.len() == 2 && areas[0][0] < x - 8.0 && areas[0][1] < y - 9.0 && areas[0][2] > x + 8.0 && areas[0][3] > y + 27.0, "{areas:?}");
        assert_eq!((tracker.highest(), tracker.top_of(6..99)), (18.0, 0.0));
        land.fog = vec![0; 256];
        assert_eq!(tracker.update(&land).rows, Some(0..16));
        // the same version: nobody looks
        land.version = 3;
        tracker.update(&land);
        land.heights[0] = 1;
        assert_eq!(tracker.update(&land), Changes::default());
        land.version = 4;
        assert_eq!(tracker.update(&land).rows, Some(0..1));
        // a land that makes no sense is no land
        land.heights.pop();
        assert!(tracker.update(&land).all);
        assert_eq!(tracker.size(), (0, 0));
    }

    #[test]
    fn water_is_as_deep_as_it_is_far_from_land() {
        use Landscape::*;
        let (w, h) = (24, 20);
        // whatever the map says
        let mut given: Vec<_> = (0..w * h).map(|i| if i % 3 == 0 { Water1 } else { Water5 }).collect();
        let shore = [(5i32, 4i32), (17, 12)];
        for (x, y) in shore {
            given[(y * w + x) as usize] = Sand;
        }
        let shown = by_depth(&given, w as usize);
        for y in 0..h {
            for x in 0..w {
                let steps = |&(a, b): &(i32, i32)| {
                    let (dx, dy) = (x - a, y - b);
                    if (dx < 0) == (dy < 0) { dx.abs().max(dy.abs()) } else { dx.abs() + dy.abs() }
                };
                let steps = shore.iter().map(steps).min().unwrap().min(8) as usize;
                let want = [Sand, Water1, Water2, Water3, Water4, Water5, Water6, Water7, Water8][steps];
                assert_eq!(shown[(y * w + x) as usize], want, "{x},{y}");
            }
        }
        // no land anywhere, and a shore that comes later changes what lies around it
        let mut land = Land::new(16, 16);
        land.landscape = vec![Water1; 256];
        let mut tracker = Tracker::default();
        tracker.update(&land);
        assert!(tracker.landscape().iter().all(|&l| l == Water8));
        land.landscape[8 * 16 + 8] = Sand;
        let changed = tracker.update(&land).landscape;
        assert!(changed.contains(&(8, 8)) && changed.contains(&(7, 8)) && changed.contains(&(9, 9)) && !changed.contains(&(0, 8)));
        assert_eq!(tracker.landscape()[8 * 16 + 7], Water1);
    }

    #[test]
    fn borders_and_waves() {
        let mut land = Land::new(16, 16);
        land.landscape = vec![Landscape::Water6; 256];
        let mut tracker = Tracker::default();
        tracker.update(&land);
        assert_eq!(tracker.waves(4), [4, 8]);
        assert!(tracker.waves(0).is_empty() && tracker.waves(12).is_empty()); // at the edge
        assert!(tracker.waves(5).is_empty() && tracker.waves(-1).is_empty());
        land.landscape[6 * 16 + 10] = Landscape::Sand; // shallow around it
        tracker.update(&land);
        assert_eq!(tracker.waves(4), [4]);
        land.landscape = vec![Landscape::Grass; 256];
        land.owner = (0..256).map(|i| if i % 16 < 8 { 0 } else { 1 }).collect();
        tracker.update(&land);
        assert_eq!(tracker.borders(3), [7, 8]);
        assert!(tracker.waves(4).is_empty());
        land.owner.clear();
        tracker.update(&land);
        assert!(tracker.borders(3).is_empty());
    }
}
