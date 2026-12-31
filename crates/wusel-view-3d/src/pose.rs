// SPDX-License-Identifier: GPL-3.0-or-later

//! The camera of somebody who plays: over the land, turned and tilted as they like, or on their feet in it.
//!
//! What part of the land they see is known to the games' tables as the middle of the flat picture and how
//! much it is enlarged. That stays so: a [`Pose`] says only what a flat picture cannot, and tells the new
//! middle whenever it has moved. So jumps, the small map and going back to the flat picture work as ever.

use std::f32::consts::{PI, TAU};

use wusel_gpu::Camera;
use wusel_gpu3d::camera::{Eye, Slant};
use wusel_gpu3d::View;
use wusel_land::DEEP;

use crate::Ground;

/// Between the upper and the lower edge of the picture
const ANGLE: f32 = 0.75;
/// Nearer than this to a camera over the land leaves are not in the way.
const CLEAR: f32 = 6.0;
/// How tall somebody on their feet is, and how high they can rise
const TALL: [f32; 2] = [1.9, 60.0];
/// Units a second on foot
const WALK: f32 = 7.0;
/// How steep and how flat one can look at the land from above
const TILTS: [f32; 2] = [-1.5, -0.12];
/// The same for somebody's head
const NODS: [f32; 2] = [-1.5, 1.4];
/// Seconds from one pose to another
const FLIGHT: f32 = 0.7;

/// How the flat picture of a game shows its world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flat {
    /// From node to node there, and from row to row
    pub pixels: [f32; 2],
    /// From node to node in the world
    pub field: f32,
    /// Pixels up for one unit of height
    pub lift: f32,
}

impl Flat {
    /// Units of the world for a pixel, to the right and down.
    fn units(&self) -> [f32; 2] {
        [self.field / self.pixels[0], self.field * DEEP / self.pixels[1]]
    }

    /// Where a place of the world is on the picture, if it is so high.
    pub fn on(&self, [x, z]: [f32; 2], high: f32) -> [f32; 2] {
        let [right, down] = self.units();
        [x / right, z / down - high * self.lift]
    }

    /// What place is seen there.
    pub fn under(&self, [x, y]: [f32; 2], high: impl Fn(f32, f32) -> f32) -> [f32; 2] {
        /// No mountain hides more rows than that
        const ROWS: usize = 24;
        let [right, down] = self.units();
        let x = x * right;
        // How much too far down on the picture a place is
        let over = |z: f32| z / down - high(x, z) * self.lift - y;
        // The one in front of all others is seen. So one comes from the south, until it is too far up
        let step = self.field / 4.0;
        let first = y * down;
        let south = (0..ROWS * 4).rev().map(|i| first + i as f32 * step);
        let mut north = south.clone().find(|z| over(*z) <= 0.0).unwrap_or(first);
        // (deep below the water)
        while over(north) > 0.0 {
            north -= step;
        }
        let mut deep = north + step;
        for _ in 0..12 {
            let middle = (north + deep) / 2.0;
            if over(middle) < 0.0 { north = middle } else { deep = middle }
        }
        [x, deep]
    }
}

/// The world, and what part of it the table says that is seen.
#[derive(Clone, Copy)]
pub struct Site<'a> {
    pub ground: Ground<'a>,
    pub flat: Flat,
    /// See [`crate::view::Realm::again`].
    pub again: f32,
    pub camera: Camera,
    /// Of the picture, in pixels
    pub size: (u32, u32),
    /// Brings the middle of a flat picture back to the map.
    pub keep: &'a dyn Fn([f32; 2]) -> [f32; 2],
    /// Is there a house where nobody can be on foot?
    pub walls: &'a dyn Fn([f32; 3]) -> bool,
}

impl Site<'_> {
    /// Units of the world for a pixel in the middle of the picture.
    fn unit(&self) -> f32 {
        self.flat.field / self.flat.pixels[0] / self.camera.zoom
    }

    fn aspect(&self) -> f32 {
        self.size.0.max(1) as f32 / self.size.1.max(1) as f32
    }

    /// From a camera over the land to the middle of its picture.
    fn far(&self) -> f32 {
        self.size.1.max(1) as f32 * self.unit() / (2.0 * (ANGLE / 2.0).tan())
    }

    /// How high the middle of the picture is: that of much ground from far away, so that the camera doesn't go up
    /// and down with each hill, and of what one looks at from near.
    fn mean(&self, [x, z]: [f32; 2]) -> f32 {
        self.ground.mean(x, z, (self.far() * 0.2).min(20.0))
    }
}

/// How somebody looks at the land.
#[derive(Clone, Debug)]
pub struct Pose {
    turn: f32,
    tilt: f32,
    /// Of whoever is on their feet: how high above the ground their eyes are, and how they hold their head
    walk: Option<[f32; 2]>,
    /// The place in the middle, or where somebody stands
    at: [f32; 2],
    /// The middle of the flat picture that belongs to it
    seen: [f32; 2],
    /// How high the middle of the picture is taken to be there, once somebody has moved it: see [`Pose::settle`]
    level: Option<f32>,
    /// From where the camera flies to where it should be, and how much of the way is behind it
    flight: Option<(Eye, f32)>,
}

impl Pose {
    /// As the flat picture shows it.
    pub fn new(flat: &Flat) -> Pose {
        Pose { turn: 0.0, tilt: Slant::tilt_of(flat.pixels[0], flat.pixels[1]), walk: None, at: [0.0; 2], seen: [f32::NAN; 2], level: None, flight: None }
    }

    /// Is somebody on their feet?
    pub fn walks(&self) -> bool {
        self.walk.is_some()
    }

    /// Clockwise from the north.
    pub fn turned(&self) -> f32 {
        self.turn
    }

    /// The place in the middle: the table may have shown another one meanwhile.
    fn place(&self, site: &Site) -> [f32; 2] {
        if self.seen == site.camera.center { self.at } else { site.flat.under(site.camera.center, |x, z| site.ground.height(x, z)) }
    }

    /// How high the middle of the picture is.
    fn level(&self, site: &Site) -> f32 {
        self.level_at(site, || self.place(site))
    }

    /// The same for whoever knows already where that is.
    fn level_at(&self, site: &Site, place: impl FnOnce() -> [f32; 2]) -> f32 {
        let known = self.level.filter(|_| self.seen == site.camera.center);
        known.unwrap_or_else(|| site.mean(place()))
    }

    /// Goes there, and tells the middle of the flat picture.
    fn go(&mut self, site: &Site, at: [f32; 2]) -> [f32; 2] {
        self.level = self.walk.is_none().then(|| self.level(site));
        let there = site.flat.on(at, site.ground.height(at[0], at[1]));
        let kept = (site.keep)(there);
        let units = site.flat.units();
        let by: [f32; 2] = std::array::from_fn(|i| (kept[i] - there[i]) * units[i]);
        self.at = [at[0] + by[0], at[1] + by[1]];
        self.seen = kept;
        if let Some((from, _)) = &mut self.flight {
            (from.place[0], from.place[2]) = (from.place[0] + by[0], from.place[2] + by[1]);
        }
        kept
    }

    /// Where the camera should be.
    fn eye(&self, site: &Site) -> Eye {
        let [x, z] = self.place(site);
        let ground = |x, z| site.ground.height(x, z);
        match self.walk {
            Some([tall, head]) => Eye { place: [x, ground(x, z) + tall, z], turn: self.turn, tilt: head, angle: ANGLE },
            None => {
                let level = self.level_at(site, || [x, z]);
                Eye::over([x, level, z], site.far(), self.turn, self.tilt, ANGLE, ground)
            }
        }
    }

    pub fn view(&self, site: &Site) -> View {
        let to = self.eye(site);
        let eye = self.flight.map_or(to, |(from, done)| between(&from, &to, done * done * (3.0 - 2.0 * done)));
        let (clear, focus) = if self.walk.is_some() { (0.0, 0.0) } else { (CLEAR, site.far()) };
        eye.view(site.aspect()).clearing(clear).focusing(focus).beginning_again(site.again)
    }

    /// Begins to fly from where the camera is to where it will be.
    fn depart(&mut self, site: &Site) {
        let from = self.eye(site);
        self.flight = Some((self.flight.map_or(from, |(before, done)| between(&before, &from, done)), 0.0));
    }

    /// Lets time pass.
    pub fn tick(&mut self, seconds: f32) {
        if let Some((_, done)) = &mut self.flight {
            *done += seconds / FLIGHT;
            if *done >= 1.0 {
                self.flight = None;
            }
        }
    }

    /// Lets the camera follow the height of the land it moves over, little by little and only if that is quite
    /// another one: it goes over the level ground of a house and over small hills as if they were not there.
    pub fn settle(&mut self, site: &Site, seconds: f32) {
        /// So much of the distance to the middle of the picture that may lie higher or lower
        const FREE: f32 = 0.05;
        /// Of what is more than that so much is gone after a second: all but a seventh
        const PACE: f32 = 2.0;
        if self.level.is_some() && self.seen == site.camera.center {
            let (level, free) = (self.level(site), FREE * site.far());
            let off = site.mean(self.at) - level;
            self.level = Some(level + (off - off.clamp(-free, free)) * (1.0 - (-PACE * seconds).exp()));
        }
    }

    /// Stands up in the middle of the picture, or looks from above again. If there is a house, it is in front of
    /// them then.
    pub fn stand(&mut self, site: &Site) -> [f32; 2] {
        let mut at = self.place(site);
        self.depart(site);
        self.walk = if self.walk.is_none() { Some([TALL[0], -0.05]) } else { None };
        if self.walk.is_some() {
            at = self.beside(site, at);
        }
        self.go(site, at)
    }

    /// For every picture: whoever walks and was taken into a house, as by a click on the small map, stands
    /// in front of it.
    pub fn follow(&mut self, site: &Site) -> [f32; 2] {
        if self.walk.is_none() || self.seen == site.camera.center {
            return site.camera.center;
        }
        let at = self.place(site);
        self.go(site, self.beside(site, at))
    }

    /// Can somebody on their feet be there?
    fn free(&self, site: &Site, [x, z]: [f32; 2]) -> bool {
        self.walk.is_none_or(|[tall, _]| !(site.walls)([x, site.ground.height(x, z) + tall, z]))
    }

    /// The same place, or if a house is there, one from where it is seen: some steps back, or to some side if
    /// that is not possible.
    fn beside(&self, site: &Site, at: [f32; 2]) -> [f32; 2] {
        /// Half units back until one is outside, and then to see more than a wall
        const BACK: i32 = 60;
        const MORE: i32 = 10;
        if self.free(site, at) {
            return at;
        }
        let ways = [0.0, 0.5, -0.5, 1.0, -1.0, 1.5, -1.5, 2.0, -2.0, 2.5, -2.5, PI].map(|aside| (self.turn + aside).sin_cos());
        let found = ways.into_iter().find_map(|(sin, cos)| {
            let back = |by: i32| [at[0] - sin * by as f32 / 2.0, at[1] + cos * by as f32 / 2.0];
            let out = (1..BACK).find(|by| self.free(site, back(*by)))?;
            (out..out + MORE).take_while(|by| self.free(site, back(*by))).last().map(back)
        });
        found.unwrap_or(at)
    }

    /// Looks north and as steep as the flat picture does, or straight ahead on foot.
    pub fn straight(&mut self, site: &Site) {
        self.depart(site);
        match &mut self.walk {
            Some([_, head]) => *head = 0.0,
            None => (self.turn, self.tilt) = (0.0, Pose::new(&site.flat).tilt),
        }
    }

    /// Turns to the right and looks further up, in radians. From above the place in the middle stays there.
    pub fn look(&mut self, right: f32, up: f32) {
        self.turn = (self.turn + right).rem_euclid(TAU);
        match &mut self.walk {
            Some([_, head]) => *head = (*head + up).clamp(NODS[0], NODS[1]),
            None => self.tilt = (self.tilt + up).clamp(TILTS[0], TILTS[1]),
        }
    }

    /// Turns to the right around what is at a place of the picture, or around whoever is on foot.
    pub fn turn_at(&mut self, site: &Site, right: f32, there: [f32; 2]) -> [f32; 2] {
        let at = self.place(site);
        let before = self.plane(site, there).filter(|_| self.walk.is_none());
        self.look(right, 0.0);
        match (before, self.plane(site, there)) {
            (Some(before), Some(after)) => self.go(site, std::array::from_fn(|i| at[i] + before[i] - after[i])),
            _ => site.camera.center,
        }
    }

    /// To the right and ahead in the world.
    fn ways(&self) -> [[f32; 2]; 2] {
        let (sin, cos) = self.turn.sin_cos();
        [[cos, sin], [sin, -cos]]
    }

    fn aside(&mut self, site: &Site, right: f32, ahead: f32) -> [f32; 2] {
        let at = self.place(site);
        let [r, a] = self.ways();
        let to: [f32; 2] = std::array::from_fn(|i| at[i] + r[i] * right + a[i] * ahead);
        // Along a wall instead of into it. (Around whom a house was built, they may leave it)
        let ways = [to, [to[0], at[1]], [at[0], to[1]], at];
        let free = ways.into_iter().find(|to| self.free(site, *to)).filter(|_| self.free(site, at));
        self.go(site, free.unwrap_or(to))
    }

    /// Moves the picture by pixels, to the right and down.
    pub fn scroll(&mut self, site: &Site, [right, down]: [f32; 2]) -> [f32; 2] {
        let unit = site.unit();
        // (what is seen from the side is shorter; but nobody wants to fly to the horizon)
        let steep = (-self.tilt.sin()).max(0.35);
        self.aside(site, right * unit, -down * unit / steep)
    }

    /// For somebody who holds keys to the right and down for some time, both from -1 to 1. From above: `pixels` are
    /// as far as that would be.
    pub fn steer(&mut self, site: &Site, [right, down]: [f32; 2], pixels: f32, seconds: f32) -> [f32; 2] {
        match self.walk {
            Some([tall, _]) => {
                let far = WALK * (tall / TALL[0]).min(8.0) * seconds;
                self.aside(site, right * far, -down * far)
            }
            None => self.scroll(site, [right * pixels, down * pixels]),
        }
    }

    /// Where the land in the middle would be seen there if it were flat, as seen from above it.
    fn plane(&self, site: &Site, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let to = self.eye(site);
        let high = self.level(site);
        let [from, way] = to.view(site.aspect()).ray([x / site.size.0.max(1) as f32, y / site.size.1.max(1) as f32]);
        let far = (high - from[1]) / way[1].min(-1e-6);
        // (close to the horizon a pixel is a mile)
        let most = 4.0 * (from[1] - high) / -to.tilt.min(-0.05).sin();
        (from[1] > high && far > 0.0 && far < most).then(|| [from[0] + way[0] * far, from[2] + way[2] * far])
    }

    /// Takes the land with the hand: what was at one place of the picture is at another then.
    pub fn drag(&mut self, site: &Site, from: [f32; 2], to: [f32; 2]) -> [f32; 2] {
        match (self.plane(site, from), self.plane(site, to)) {
            (Some(a), Some(b)) => {
                let at = self.place(site);
                self.go(site, std::array::from_fn(|i| at[i] + a[i] - b[i]))
            }
            _ => self.scroll(site, std::array::from_fn(|i| from[i] - to[i])),
        }
    }

    /// Shows the land `by` times as large, and leaves what is at a place of the picture where it is. On foot one
    /// rises or comes down instead. Tells the middle and how much is enlarged.
    pub fn zoom(&mut self, site: &Site, zoom: f32, there: [f32; 2]) -> Camera {
        let by = zoom / site.camera.zoom;
        if let Some([tall, _]) = &mut self.walk {
            *tall = (*tall / by).clamp(TALL[0], TALL[1]);
            return site.camera;
        }
        let at = self.place(site);
        let closer = Site { camera: Camera { zoom, ..site.camera }, ..*site };
        let before = self.plane(site, there);
        // (the closer, the more it matters how high the ground right there is)
        self.level = None;
        let (Some(before), Some(after)) = (before, self.plane(&closer, there)) else {
            return Camera { center: self.go(&closer, at), zoom };
        };
        Camera { center: self.go(&closer, std::array::from_fn(|i| at[i] + before[i] - after[i])), zoom }
    }
}

/// On the way from one to the other.
fn between(from: &Eye, to: &Eye, done: f32) -> Eye {
    let mix = |a: f32, b: f32| a + (b - a) * done;
    // (the shorter way round)
    let turn = (to.turn - from.turn + PI).rem_euclid(TAU) - PI;
    Eye {
        place: std::array::from_fn(|i| mix(from.place[i], to.place[i])),
        turn: from.turn + turn * done,
        tilt: mix(from.tilt, to.tilt),
        angle: mix(from.angle, to.angle),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wusel_land::{Cover, Land, Shape};

    const SIZE: (u32, u32) = (1200, 800);

    /// A map that goes round, with a ridge from the west to the east.
    fn land() -> Land {
        let shape = Shape { columns: 64, rows: 64, field: 6.0, round: Some(32) };
        let heights = (0..shape.nodes()).map(|i| if (28..32).contains(&(i / 64)) { 9.0 } else { 1.0 }).collect();
        Land::new(shape, heights, Cover::Triangles(vec![[wusel_land::Ground::Meadow; 2]; shape.nodes()]), &[])
    }

    fn flat() -> Flat {
        crate::maps::SECOND.flat()
    }

    fn keep([x, y]: [f32; 2]) -> [f32; 2] {
        let (wide, high) = (64.0 * 56.0, 64.0 * 28.0);
        [x.rem_euclid(wide), y.rem_euclid(high)]
    }

    fn site<'a>(land: &'a Land, center: [f32; 2], zoom: f32) -> Site<'a> {
        Site { ground: Ground(land), flat: flat(), again: f32::INFINITY, camera: Camera { center, zoom }, size: SIZE, keep: &keep, walls: &|_| false }
    }

    fn close(a: [f32; 2], b: [f32; 2], by: f32) -> bool {
        (0..2).all(|i| (a[i] - b[i]).abs() < by)
    }

    /// From wherever somebody looks down: what they look at is never lost in haze, and there is some behind it.
    #[test]
    fn haze_begins_behind_the_place_in_the_middle() {
        let land = land();
        let fades = |zoom| {
            let site = site(&land, [900.0, 900.0], zoom);
            (site.far(), crate::wild::fades(&Pose::new(&site.flat).view(&site)))
        };
        let usual = crate::wild::LIGHT.fades;
        assert_eq!(fades(1.0).1, usual);
        let (far, [near, end]) = fades(0.05);
        assert!(far > usual[1] && near >= far && end > near * 1.5 && end < far * 2.0, "{far} {near} {end}");
        // (nobody on their feet sees further than usual)
        let site = site(&land, [900.0, 900.0], 0.05);
        let mut pose = Pose::new(&site.flat);
        pose.walk = Some([TALL[0], 0.0]);
        assert_eq!(crate::wild::fades(&pose.view(&site)), usual);
    }

    /// The maps of Settlers II go round: they are gone in the haze before they begin again.
    #[test]
    fn nobody_sees_a_place_twice() {
        let usual = crate::wild::LIGHT.fades;
        let view = Eye::around([0.0; 3], 90.0, 0.0, -0.7, ANGLE).view(1.6).focusing(90.0);
        assert_eq!(crate::wild::fades(&view), usual, "a map with an edge");
        let [near, end] = crate::wild::fades(&view.beginning_again(300.0));
        assert!(near > 90.0 * 1.5 && end > near * 1.3 && end < 90.0 + 300.0, "{near} {end}");
        // from so far above that all of it is in the picture: the middle is clear all the same
        let [near, end] = crate::wild::fades(&view.focusing(500.0).beginning_again(300.0));
        assert!(near >= 500.0 && end > near * 1.3, "{near} {end}");
        // a large map: as usual
        assert_eq!(crate::wild::fades(&view.beginning_again(3000.0)), usual);
    }

    #[test]
    fn a_place_is_found_where_the_flat_picture_shows_it() {
        let land = land();
        let ground = Ground(&land);
        let high = |x: f32, z: f32| ground.height(x, z);
        let again = |z: f32| flat().under(flat().on([90.0, z], high(90.0, z)), high);
        // Behind the ridge, on it and before it
        for z in [40.0, 100.0, 152.0, 175.0, 240.0] {
            assert!(close(again(z), [90.0, z], 0.05), "{z}: {:?}", again(z));
        }
        // Close behind it one sees only its side
        assert!(again(141.0)[1] > 145.0, "{:?}", again(141.0));
    }

    #[test]
    fn the_first_picture_shows_what_the_flat_one_did() {
        let land = land();
        // (as far from the ridge as the view is wide)
        let center = [1500.0, 1500.0];
        let site = site(&land, center, 1.0);
        let view = Pose::new(&site.flat).view(&site);
        // A node beside the middle, and one a row further down
        for (by, right, down) in [([0.0, 0.0], 0.0, 0.0), ([6.0, 0.0], 56.0, 0.0), ([0.0, 6.0 * DEEP], 0.0, 28.0)] {
            let [x, z] = site.flat.under(center, |x, z| site.ground.height(x, z));
            let (x, z) = (x + by[0], z + by[1]);
            let ([x, y], _) = view.on([x, site.ground.height(x, z), z]).expect("in front of the camera");
            let seen = [x * 1200.0 - 600.0, y * 800.0 - 400.0];
            assert!(close(seen, [right, down], 2.0), "{seen:?} and not {:?}", [right, down]);
        }
    }

    /// What is seen of the ground at a place of the picture.
    fn below(pose: &Pose, site: &Site, at: [f32; 2]) -> [f32; 2] {
        let [from, way] = pose.view(site).ray([at[0] / 1200.0, at[1] / 800.0]);
        let far = site.ground.hit(from, way, 20.0, 1e4).expect("the ground");
        [from[0] + way[0] * far, from[2] + way[2] * far]
    }

    #[test]
    fn the_land_follows_the_hand_and_stays_below_the_pointer() {
        let land = land();
        let before = site(&land, [1500.0, 1400.0], 1.0);
        let mut pose = Pose::new(&before.flat);
        pose.look(0.8, -0.2);
        let (from, to) = ([500.0, 500.0], [640.0, 420.0]);
        let held = below(&pose, &before, from);
        let after = site(&land, pose.drag(&before, from, to), 1.0);
        assert!(close(below(&pose, &after, to), held, 0.1), "{held:?} is at {:?}", below(&pose, &after, to));
        let camera = pose.zoom(&after, 2.0, to);
        assert_eq!(camera.zoom, 2.0);
        let closer = site(&land, camera.center, 2.0);
        assert!(close(below(&pose, &closer, to), held, 0.1));
        let turned = site(&land, pose.turn_at(&closer, 0.5, to), 2.0);
        assert!((pose.turned() - 1.3).abs() < 1e-4 && close(below(&pose, &turned, to), held, 0.1));
    }

    #[test]
    fn keys_go_where_one_looks() {
        let land = land();
        let first = site(&land, [1500.0, 1400.0], 1.0);
        let mut pose = Pose::new(&first.flat);
        // Eastwards: ahead is where the flat picture has its right side
        pose.look(PI / 2.0, 0.0);
        let there = pose.steer(&first, [0.0, -1.0], 100.0, 0.1);
        assert!(there[0] > 1550.0 && (there[1] - 1400.0).abs() < 1.0, "{there:?}");
        let on = site(&land, there, 1.0);
        let stood = pose.stand(&on);
        assert!(close(stood, there, 0.01) && pose.walks());
        pose.tick(1.0);
        let walked = pose.steer(&site(&land, stood, 1.0), [0.0, -1.0], 100.0, 1.0);
        // A second on foot
        assert!((walked[0] - stood[0] - WALK / 6.0 * 56.0).abs() < 0.5, "{walked:?}");
        let eye = pose.view(&site(&land, walked, 1.0)).eye;
        assert!((eye[1] - 1.0 - TALL[0]).abs() < 0.2, "{eye:?}");
    }

    #[test]
    fn nobody_walks_into_a_house() {
        let land = land();
        let first = site(&land, [1500.0, 1400.0], 1.0);
        let [x, z] = first.flat.under(first.camera.center, |x, z| first.ground.height(x, z));
        // Eight wide and deep, five high
        let walls = |at: [f32; 3]| (at[0] - x).abs() < 4.0 && (at[2] - z).abs() < 4.0 && at[1] < 6.0;
        let there = |center: [f32; 2]| Site { walls: &walls, camera: Camera { center, zoom: 1.0 }, ..first };
        let mut pose = Pose::new(&first.flat);
        let stood = pose.stand(&there(first.camera.center));
        let [_, _, south, _] = { pose.tick(1.0); pose.view(&there(stood)).eye };
        assert!(south - z > 6.0 && south - z < 12.0, "{} before it", south - z);
        // Two seconds ahead: there is a wall. Then aside along it, and past it
        let on = |pose: &mut Pose, mut center: [f32; 2], way: [f32; 2]| {
            for _ in 0..40 {
                center = pose.steer(&there(center), way, 5.0, 0.05);
            }
            center
        };
        let before = on(&mut pose, stood, [0.0, -1.0]);
        let eye = pose.view(&there(before)).eye;
        assert!((eye[0] - x).abs() < 0.1 && (4.0..4.5).contains(&(eye[2] - z)), "{eye:?} at {x}, {z}");
        let along = on(&mut pose, before, [0.7, -0.7]);
        let eye = pose.view(&there(along)).eye;
        assert!(eye[0] > x + 4.0 && eye[2] < z + 4.0, "{eye:?} at {x}, {z}");
        // The small map takes them right into it: they stand before it again
        let again = pose.follow(&there(first.camera.center));
        assert!(close(again, stood, 0.5), "{again:?} {stood:?}");
        // High enough one sees over the roof
        let risen = pose.zoom(&there(again), 0.2, [0.0; 2]).center;
        let over = on(&mut pose, risen, [0.0, -0.35]);
        assert!(pose.view(&there(over)).eye[2] < z + 4.0);
    }

    #[test]
    fn a_jump_of_the_table_counts() {
        let land = land();
        let first = site(&land, [1500.0, 1400.0], 1.0);
        let mut pose = Pose::new(&first.flat);
        let there = pose.scroll(&first, [10.0, 0.0]);
        // The small map showed another place, and then one goes on from there
        let other = site(&land, [there[0] + 900.0, there[1]], 1.0);
        let on = pose.scroll(&other, [10.0, 0.0]);
        assert!(close(on, [there[0] + 910.0, there[1]], 0.5), "{on:?}");
    }

    #[test]
    fn going_round_the_world_is_no_jump() {
        let land = land();
        let first = site(&land, [2.0, 1400.0], 1.0);
        let mut pose = Pose::new(&first.flat);
        let round = pose.scroll(&first, [-10.0, 0.0]);
        assert!((round[0] - (64.0 * 56.0 - 8.0)).abs() < 0.5, "{round:?}");
        let on = pose.scroll(&site(&land, round, 1.0), [10.0, 0.0]);
        assert!(close(on, [2.0, 1400.0], 0.5), "{on:?}");
    }

    #[test]
    fn the_camera_flies_and_arrives() {
        let land = land();
        let site = site(&land, [1500.0, 1400.0], 1.0);
        let mut pose = Pose::new(&site.flat);
        pose.look(5.0, 0.3);
        let high = pose.view(&site).eye[1];
        pose.stand(&site);
        assert!((pose.view(&site).eye[1] - high).abs() < 0.01, "it begins where it was");
        pose.tick(FLIGHT / 2.0);
        let half = pose.view(&site).eye[1];
        assert!(half < high - 1.0 && half > TALL[0] + 2.0, "{half}");
        pose.tick(FLIGHT);
        assert!((pose.view(&site).eye[1] - 1.0 - TALL[0]).abs() < 0.2);
    }

    /// The ground of a house on a slope is level, with steps around it.
    #[test]
    fn the_camera_goes_calmly_over_houses_and_up_mountains() {
        let shape = Shape { columns: 64, rows: 64, field: 6.0, round: Some(32) };
        // Up to the east, one height of the second game for each field. Behind the house a mountain, or none
        let high = |x: i32, top: f32| 0.5 * (32 - (x - 32).abs()) as f32 + top * (3 - (x - 43).abs()).clamp(0, 2) as f32 / 2.0;
        for (top, calm) in [(0.0, 1.0), (6.0, 8.0)] {
            let heights = (0..shape.nodes() as i32).map(|i| high(i % 64, top)).collect();
            let mut land = Land::new(shape, heights, Cover::Triangles(vec![[wusel_land::Ground::Meadow; 2]; shape.nodes()]), &[]);
            let at = shape.place((36, 20));
            land.build(&[wusel_land::Yard { at, wide: 7.0, level: 7.0, way: [at[0], at[1] + 9.0], across: 2.0 }]);
            for zoom in [1.0, 2.0, 4.0] {
                let begin = [(at[0] - 12.0) / 6.0 * 56.0, at[1] / (6.0 * DEEP) * 28.0];
                let first = site(&land, begin, zoom);
                let mut pose = Pose::new(&first.flat);
                let (mut center, mut before) = (begin, pose.view(&first).eye);
                let mut most = 0.0f32;
                for _ in 0..600 {
                    center = pose.scroll(&site(&land, center, zoom), [6.0, 0.0]);
                    let on = site(&land, center, zoom);
                    pose.settle(&on, 1.0 / 60.0);
                    let eye = pose.view(&on).eye;
                    assert!(eye[1] > on.ground.height(eye[0], eye[2]) + 1.0, "in the ground");
                    // Pixels that the middle of the picture goes up or down from one picture to the next
                    most = most.max((eye[1] - before[1]).abs() / on.unit());
                    before = eye;
                }
                assert!(most < calm, "{most} pixels at once, enlarged {zoom}, mountain of {top}");
                // And in the end it is about as high above the land as ever
                let on = site(&land, center, zoom);
                (0..240).for_each(|_| pose.settle(&on, 1.0 / 60.0));
                let off = pose.level(&on) - on.mean(pose.place(&on));
                assert!(off.abs() < 0.06 * on.far(), "{off}");
            }
        }
    }
}
