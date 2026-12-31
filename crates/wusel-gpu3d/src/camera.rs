// SPDX-License-Identifier: GPL-3.0-or-later

//! From where the world is seen: by an eye anywhere in it ([`Eye`]), or the way the old
//! games show it, from far above at a slant ([`Slant`]). Both make a [`View`]; the
//! renderer knows only that.

use crate::math::{Matrix, Vec3, add, cross, dot, sub, times, unit};

/// What is nearer than this to an [`Eye`] is not seen.
const NEAR: f32 = 0.1;

/// Everything the renderer has to know about a camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// From the world to the picture. Depth is 1 close to the viewer and falls to 0: so the
    /// precision is where it is needed.
    pub matrix: Matrix,
    /// Where the viewer is (last number 1), or the direction towards them (0) if all rays are parallel.
    pub eye: [f32; 4],
    /// Where the middle of the picture looks, and what comes to that at its right and its upper edge
    pub rays: [Vec3; 3],
    /// Middle and radius of a ball that holds all the ground that is seen, if that has an end
    pub ground: Option<(Vec3, f32)>,
    /// Nearer than this leaves begin to vanish, so that a crown is not in the way of a camera that is in it.
    pub clear: f32,
    /// How far away the ground is that somebody over the land looks at: there shadows are finest. 0 if they are
    /// in the middle of it.
    pub focus: f32,
    /// How far away the land begins again, if it goes round: nobody is to see a place twice. Without end if it has an edge.
    pub again: f32,
}

impl View {
    /// The same with another [`View::clear`].
    pub fn clearing(self, clear: f32) -> View {
        View { clear, ..self }
    }

    /// The same with another [`View::focus`].
    pub fn focusing(self, focus: f32) -> View {
        View { focus, ..self }
    }

    /// The same with another [`View::again`].
    pub fn beginning_again(self, again: f32) -> View {
        View { again, ..self }
    }

    /// Could any of a ball be in the picture? (Sometimes yes for one just outside.)
    pub fn sees(&self, middle: Vec3, radius: f32) -> bool {
        self.edges().see(middle, radius)
    }

    /// What limits the picture, for whoever asks for many balls.
    pub fn edges(&self) -> Edges {
        let m = &self.matrix.0;
        let row = |i: usize| [m[0][i], m[1][i], m[2][i], m[3][i]];
        let last = row(3);
        let edge = |i: usize, sign: f32| {
            let edge = row(i);
            let plane: [f32; 4] = std::array::from_fn(|k| last[k] + sign * edge[k]);
            let long = dot([plane[0], plane[1], plane[2]], [plane[0], plane[1], plane[2]]).sqrt();
            plane.map(|p| p / long)
        };
        // Behind the eye, if the rays meet there
        let back = if last[..3] == [0.0; 3] { [0.0, 0.0, 0.0, f32::MAX] } else { last };
        Edges([edge(0, 1.0), edge(0, -1.0), edge(1, 1.0), edge(1, -1.0), back])
    }

    /// How large a pixel is in the world if the picture has `high` of them from top to bottom: for
    /// an eye at a distance of 1, as many times larger further away.
    pub fn pixel(&self, high: f32) -> f32 {
        let up = [0, 1, 2].map(|i| self.matrix.0[i][1]);
        2.0 / (dot(up, up).sqrt() * high)
    }

    /// How far a ball is from the eye at least; 1 for all of them if the rays are parallel. Times
    /// [`View::pixel`] that is the size of a pixel there.
    pub fn distance(&self, middle: Vec3, radius: f32) -> f32 {
        let [x, y, z, one] = self.eye;
        if one == 0.0 {
            return 1.0;
        }
        let way = sub(middle, [x, y, z]);
        (dot(way, way).sqrt() - radius).max(NEAR)
    }

    /// What one sees at a place of the picture, from its upper left (0, 0) to its lower right corner
    /// (1, 1): from where that ray comes, and which way it goes, with a length of 1.
    pub fn ray(&self, [x, y]: [f32; 2]) -> [Vec3; 2] {
        let (x, y) = (2.0 * x - 1.0, 1.0 - 2.0 * y);
        let [ahead, right, up] = self.rays;
        let [ex, ey, ez, one] = self.eye;
        if one != 0.0 {
            return [[ex, ey, ez], unit(add(ahead, add(times(right, x), times(up, y))))];
        }
        // (without perspective the rows of the matrix stand upright on each other)
        let m = &self.matrix.0;
        let from = [x, y, 1.0].into_iter().enumerate().fold([0.0; 3], |sum, (i, to)| {
            let row = [m[0][i], m[1][i], m[2][i]];
            add(sum, times(row, (to - m[3][i]) / dot(row, row)))
        });
        [from, unit(ahead)]
    }

    /// Where a place is on the picture, as in [`View::ray`], and how far ahead: a pixel there is so many
    /// times as large as [`View::pixel`]. None if it is behind the eye.
    pub fn on(&self, place: Vec3) -> Option<([f32; 2], f32)> {
        View::divided(self.matrix.point(place))
    }

    /// The same for what [`View::matrix`] makes of a place.
    pub fn divided([x, y, _, w]: [f32; 4]) -> Option<([f32; 2], f32)> {
        (w >= NEAR).then(|| ([0.5 + 0.5 * x / w, 0.5 - 0.5 * y / w], w))
    }

    /// Less for what is in front of something else.
    pub fn away(&self, middle: Vec3) -> f32 {
        let [x, y, z, one] = self.eye;
        if one == 0.0 { -dot(middle, [x, y, z]) } else { self.distance(middle, 0.0) }
    }

    /// Middle and radius of what is seen of the world if nothing is seen further away than `far`.
    pub fn reach(&self, far: f32) -> (Vec3, f32) {
        let [x, y, z, _] = self.eye;
        self.ground.unwrap_or(([x, y, z], far))
    }

    /// How far outside of the picture `from` anything can be that is in this one, if nothing is seen further away
    /// than `far`.
    pub fn beyond(&self, from: &View, far: f32) -> f32 {
        let (middle, radius) = self.reach(far);
        let long = |[x, y, z]: Vec3| x.hypot(y).hypot(z);
        let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|at| {
            let ([eye, way], [eye_then, way_then]) = (self.ray(at), from.ray(at));
            // (whatever is in the picture lies between these four, and so far away at most)
            let far = long(sub(middle, eye)) + radius;
            long(sub(eye, eye_then)) + far * long(sub(way, way_then))
        });
        corners.into_iter().fold(0.0, f32::max)
    }
}

/// The planes that limit a picture.
#[derive(Clone, Copy, Debug)]
pub struct Edges(pub(crate) [[f32; 4]; 5]);

impl Edges {
    /// How far a place is inside, from the edge it is closest to.
    fn inside(&self, [x, y, z]: Vec3) -> f32 {
        self.0.iter().map(|[a, b, c, d]| a * x + b * y + c * z + d).fold(f32::MAX, f32::min)
    }

    /// Could any of a ball be in the picture?
    pub fn see(&self, middle: Vec3, radius: f32) -> bool {
        self.inside(middle) > -radius
    }

    /// Could any of a ball be in the picture while it moves by `way`? (Never no if it could, sometimes
    /// yes if it could not.)
    pub fn pass(&self, middle: Vec3, radius: f32, way: Vec3) -> bool {
        self.0.iter().all(|[a, b, c, d]| {
            let from = dot([*a, *b, *c], middle) + d;
            from.max(from + dot([*a, *b, *c], way)) > -radius
        })
    }

    /// Is all of it?
    pub fn hold(&self, middle: Vec3, radius: f32) -> bool {
        self.inside(middle) > radius
    }
}

/// Right, up and ahead for somebody who looks that way.
fn directions(turn: f32, tilt: f32) -> [Vec3; 3] {
    let ((sin, cos), (up, along)) = (turn.sin_cos(), tilt.sin_cos());
    let ahead = [sin * along, up, -cos * along];
    let right = [cos, 0.0, sin];
    [right, cross(right, ahead), ahead]
}

/// The world as seen from `from`: x to the right, y up, z towards the viewer.
fn looking([right, up, ahead]: [Vec3; 3], from: Vec3) -> Matrix {
    let column = |i: usize| [right[i], up[i], -ahead[i], 0.0];
    let middle = [-dot(right, from), -dot(up, from), dot(ahead, from), 1.0];
    Matrix([column(0), column(1), column(2), middle])
}

/// An eye that can be anywhere: it flies, or walks on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub place: Vec3,
    pub turn: f32,
    pub tilt: f32,
    /// Angle between the upper and the lower edge of the picture
    pub angle: f32,
}

impl Eye {
    /// Looks at `middle` from `distance` away, `turn` and `tilt` as the eye then has them.
    pub fn around(middle: Vec3, distance: f32, turn: f32, tilt: f32, angle: f32) -> Eye {
        let [_, _, ahead] = directions(turn, tilt);
        Eye { place: sub(middle, times(ahead, distance)), turn, tilt, angle }
    }

    /// The same, but from higher up if there is `ground` in the way.
    pub fn over(middle: Vec3, distance: f32, turn: f32, tilt: f32, angle: f32, ground: impl Fn(f32, f32) -> f32) -> Eye {
        /// So far above the ground the eye is at least, and the way to it in proportion
        const LEAST: f32 = 1.5;
        /// So much of the distance the ground close to the middle may be higher than that: it hides little
        const BUMPS: f32 = 0.12;
        const PARTS: usize = 24;
        let [_, _, [x, _, z]] = directions(turn, 0.0);
        let along = distance * tilt.cos();
        // (the middle may be below a hill there)
        let above = (ground(middle[0], middle[2]) - middle[1]).max(0.0);
        let steep = (1..=PARTS).map(|i| {
            let part = i as f32 / PARTS as f32;
            let far = along * part;
            let high = ground(middle[0] - x * far, middle[2] - z * far) + LEAST * part - middle[1];
            ((high - (above + distance * BUMPS) * (1.0 - part)) / far.max(0.01)).atan()
        });
        Eye::around(middle, distance, turn, steep.map(|s| -s).fold(tilt, f32::min), angle)
    }

    /// `aspect`: width of the picture by its height.
    pub fn view(&self, aspect: f32) -> View {
        let scale = 1.0 / (self.angle / 2.0).tan();
        // Without an end in the distance
        let picture = Matrix([
            [scale / aspect, 0.0, 0.0, 0.0],
            [0.0, scale, 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, NEAR, 0.0],
        ]);
        let [x, y, z] = self.place;
        let directions = directions(self.turn, self.tilt);
        let [right, up, ahead] = directions;
        View {
            matrix: picture * looking(directions, self.place),
            eye: [x, y, z, 1.0],
            rays: [ahead, times(right, aspect / scale), times(up, 1.0 / scale)],
            ground: None,
            clear: 0.0,
            focus: 0.0,
            again: f32::INFINITY,
        }
    }

    /// Turns the head, never over the top or below the feet.
    pub fn look(&mut self, right: f32, up: f32) {
        self.turn = (self.turn + right).rem_euclid(std::f32::consts::TAU);
        self.tilt = (self.tilt + up).clamp(-1.55, 1.55);
    }

    /// Flies: ahead is where the eye looks, up is up.
    pub fn fly(&mut self, ahead: f32, right: f32, up: f32) {
        let [to_right, _, to_ahead] = directions(self.turn, self.tilt);
        let way = add(times(to_ahead, ahead), times(to_right, right));
        self.place = add(add(self.place, way), [0.0, up, 0.0]);
    }

    /// Walks: over the ground whose height `ground` tells for x and z, with the eye `tall` above
    /// it, as fast uphill as downhill and wherever one looks.
    pub fn walk(&mut self, ahead: f32, right: f32, tall: f32, ground: impl Fn(f32, f32) -> f32) {
        let [to_right, _, to_ahead] = directions(self.turn, 0.0);
        let way = add(times(to_ahead, ahead), times(to_right, right));
        let [x, _, z] = add(self.place, way);
        self.place = [x, ground(x, z) + tall, z];
    }
}

/// Looks at `middle` from far above, without perspective: what is far is as large as what is near.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slant {
    pub middle: Vec3,
    pub turn: f32,
    pub tilt: f32,
    /// Pixels of a unit across the view
    pub zoom: f32,
}

impl Slant {
    /// The tilt at which the old games show a grid of triangles with equal sides, whose picture is
    /// `width` pixels from node to node and `height` from row to row.
    pub fn tilt_of(width: f32, height: f32) -> f32 {
        -(height / (width * 0.75f32.sqrt())).min(1.0).asin()
    }

    /// `size` of the picture in pixels.
    pub fn view(&self, size: [f32; 2]) -> View {
        /// What is seen before and behind the middle
        const DEEP: f32 = 4096.0;
        let directions = directions(self.turn, self.tilt);
        let picture = Matrix([
            [2.0 * self.zoom / size[0], 0.0, 0.0, 0.0],
            [0.0, 2.0 * self.zoom / size[1], 0.0, 0.0],
            [0.0, 0.0, 0.5 / DEEP, 0.0],
            [0.0, 0.0, 0.5, 1.0],
        ]);
        let [x, y, z] = times(directions[2], -1.0);
        let (wide, high) = (size[0] / self.zoom, size[1] / self.zoom / self.tilt.sin().abs());
        View {
            matrix: picture * looking(directions, self.middle),
            eye: [x, y, z, 0.0],
            rays: [directions[2], [0.0; 3], [0.0; 3]],
            ground: Some((self.middle, wide.hypot(high) / 2.0)),
            clear: 0.0,
            focus: 0.0,
            again: f32::INFINITY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hills_are_not_in_the_way() {
        let see = |ground: fn(f32, f32) -> f32| Eye::over([0.0; 3], 20.0, 0.0, -0.3, 1.0, ground);
        assert_eq!(see(|_, _| 0.0), Eye::around([0.0; 3], 20.0, 0.0, -0.3, 1.0));
        // One behind the eye's back doesn't matter, one between does
        assert_eq!(see(|_, z| if z > 21.0 { 50.0 } else { 0.0 }).tilt, -0.3);
        let over = see(|_, z| if (8.0..12.0).contains(&z) { 8.0 } else { 0.0 });
        assert!(over.tilt < -0.6);
        // (as far away as it should be)
        assert!((dot(over.place, over.place).sqrt() - 20.0).abs() < 1e-3);
        let [_, y, z] = over.place;
        assert!(y / z > 8.0 / 10.0);
    }

    #[test]
    fn a_bump_beside_the_middle_does_not_tip_the_camera() {
        let bump = |x: f32, z: f32| 1.5 * (1.0 - x.hypot(z - 1.5) / 1.5).max(0.0);
        assert_eq!(Eye::over([0.0; 3], 20.0, 0.0, -0.4, 1.0, bump).tilt, -0.4);
        // From within a hill it is still above the ground
        let hill = |x: f32, z: f32| 9.0 - 0.1 * x.hypot(z);
        let eye = Eye::over([0.0; 3], 20.0, 0.0, -0.2, 1.0, hill);
        assert!(eye.place[1] > hill(eye.place[0], eye.place[2]) + 0.5, "{eye:?}");
    }

    #[test]
    fn nothing_is_further_outside_than_told() {
        let eye = |x: f32, turn: f32, tilt: f32, high: f32| Eye { place: [x, high, 7.0], turn, tilt, angle: 0.8 }.view(1.6);
        let from = eye(0.0, 0.2, -1.1, 200.0);
        let edges = from.edges();
        let views = [eye(0.0, 0.2, -1.1, 200.0), eye(9.0, 0.2, -1.1, 200.0), eye(0.0, 0.3, -1.1, 200.0), eye(-3.0, 0.15, -1.0, 210.0), eye(0.0, 0.2, -1.1, 260.0)];
        let mut last = 0.0;
        for (i, view) in views.iter().enumerate() {
            let beyond = view.beyond(&from, 500.0);
            assert_eq!(beyond == 0.0, i == 0);
            let mut most = 0.0_f32;
            for [x, y] in (0..=8).flat_map(|x| (0..=8).map(move |y| [x as f32 / 8.0, y as f32 / 8.0])) {
                let (place, way) = (view.eye, view.ray([x, y])[1]);
                let there = [0, 1, 2].map(|k| place[k] - way[k] * place[1] / way[1]);
                assert!(edges.see(there, beyond + 0.01), "{i}: {there:?}, {beyond}");
                most = most.max((0..).map(|r| r as f32).find(|r| edges.see(there, *r + 0.01)).unwrap_or(0.0));
            }
            // (and it doesn't say far more than that either)
            assert!(beyond <= 4.0 * most + 1.0, "{i}: {beyond}, {most}");
            last = beyond;
        }
        assert!(last > 10.0);
    }

    fn seen(view: &View, p: Vec3) -> [f32; 3] {
        let [x, y, z, w] = view.matrix.point(p);
        [x / w, y / w, z / w]
    }

    #[test]
    fn an_eye_sees_right_and_up() {
        let eye = Eye { place: [5.0, 2.0, 5.0], turn: 0.0, tilt: 0.0, angle: 1.0 };
        let view = eye.view(2.0);
        let [x, y, near] = seen(&view, [5.0, 2.0, 0.0]);
        assert!(x.abs() < 1e-6 && y.abs() < 1e-6);
        let [x, y, far] = seen(&view, [6.0, 3.0, -5.0]);
        assert!(x > 0.0 && y > 0.0 && near > far && far > 0.0);
        // Behind the eye
        assert!(view.matrix.point([5.0, 2.0, 9.0])[3] < 0.0);
        // Turned to the east, the south is on the right
        let view = Eye { turn: std::f32::consts::FRAC_PI_2, ..eye }.view(1.0);
        assert!(seen(&view, [9.0, 2.0, 6.0])[0] > 0.0);
    }

    #[test]
    fn around_keeps_the_middle() {
        let middle = [3.0, 1.0, -7.0];
        for turn in [0.0, 1.0, 4.0] {
            let eye = Eye::around(middle, 20.0, turn, -0.5, 0.8);
            let [x, y, _] = seen(&eye.view(1.5), middle);
            assert!(x.abs() < 1e-5 && y.abs() < 1e-5);
            assert!(eye.place[1] > middle[1]);
        }
    }

    /// Every node on the pixel where the flat picture has it.
    #[test]
    fn a_slant_fits_the_old_picture() {
        for (width, height) in [(56.0f32, 28.0f32), (32.0, 20.0)] {
            let tilt = Slant::tilt_of(width, height);
            let view = Slant { middle: [0.0; 3], turn: 0.0, tilt, zoom: 1.0 }.view([200.0; 2]);
            let row = width * 0.75f32.sqrt();
            let lift = 1.0 / tilt.cos();
            for (x, y, up) in [(1.0, 0.0, 0.0), (0.5, 1.0, 0.0), (-2.0, 3.0, 7.0)] {
                let [px, py, depth] = seen(&view, [x * width, up * lift, y * row]);
                assert!((px * 100.0 - x * width).abs() < 1e-3);
                assert!((-py * 100.0 - (y * height - up)).abs() < 1e-3);
                assert!((0.0..1.0).contains(&depth));
            }
            // What is further south is nearer
            let [near, far] = [row, -row].map(|z| seen(&view, [0.0, 0.0, z])[2]);
            assert!(near > far);
        }
    }

    #[test]
    fn a_ray_goes_through_whatever_is_on_the_picture_there() {
        let eye = Eye { place: [5.0, 2.0, 5.0], turn: 0.3, tilt: -0.2, angle: 1.0 };
        let slant = Slant { middle: [5.0, 1.0, -5.0], turn: 0.7, tilt: -0.6, zoom: 20.0 };
        for (view, far) in [(eye.view(1.5), 1.0), (slant.view([400.0, 300.0]), 0.0)] {
            let mut seen = 0;
            for i in 0..500i32 {
                let at = [i % 7, i % 11, i % 13].map(|n| n as f32 * 3.0 - 15.0);
                let Some((on, ahead)) = view.on(at) else { continue };
                let [from, way] = view.ray(on);
                let to = sub(at, from);
                let past = cross(to, way);
                assert!(dot(past, past).sqrt() < 2e-3 * (1.0 + dot(to, way)), "{at:?}: {past:?}");
                assert!(dot(to, way) > 0.0 && (dot(way, way) - 1.0).abs() < 1e-5);
                // As far as the size of a pixel there says
                let straight = dot(to, unit(view.rays[0]));
                assert!((ahead - straight * far - (1.0 - far)).abs() < 1e-3, "{ahead} {straight}");
                seen += 1;
            }
            assert!(seen > 100);
        }
        // Right is right and below is below
        let view = Eye { turn: 0.0, tilt: 0.0, ..eye }.view(1.5);
        let ([x, y], _) = view.on([6.0, 1.0, 0.0]).expect("in front");
        assert!(x > 0.5 && y > 0.5);
        assert_eq!(view.on([5.0, 2.0, 6.0]), None);
    }

    #[test]
    fn sees_what_is_in_the_picture() {
        let eye = Eye { place: [5.0, 2.0, 5.0], turn: 0.3, tilt: -0.2, angle: 1.0 };
        let slant = Slant { middle: [5.0, 0.0, -5.0], turn: 0.0, tilt: -0.6, zoom: 20.0 };
        for view in [eye.view(1.5), slant.view([400.0, 300.0])] {
            for i in 0..500i32 {
                let at = [i % 7, i % 11, i % 13].map(|n| n as f32 * 3.0 - 15.0);
                let [x, y, _, w] = view.matrix.point(at);
                let inside = w > 0.0 && x.abs() < w && y.abs() < w;
                assert!(!inside || view.sees(at, 0.0), "{at:?}");
                assert!(view.sees(at, 0.0) == inside, "{at:?}");
                assert!(view.sees(at, 90.0) && !view.edges().hold(at, 90.0));
            }
        }
    }

    #[test]
    fn walks_on_the_ground() {
        let mut eye = Eye { place: [0.0; 3], turn: 0.0, tilt: -1.0, angle: 1.0 };
        eye.walk(2.0, 1.0, 1.5, |x, z| x - z);
        assert_eq!(eye.place, [1.0, 4.5, -2.0]);
        eye.look(0.0, -9.0);
        assert!(eye.tilt > -1.56);
    }
}
