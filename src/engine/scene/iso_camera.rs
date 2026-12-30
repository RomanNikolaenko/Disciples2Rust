//! An isometric-style camera over a flat, bounded world: orthographic, looking down at
//! its pitch, turned about the vertical by its yaw. It starts from the diagonal
//! ([`START_YAW`]) at [`PITCH`], so a square map shows as a diamond, and goes about the
//! point at the screen's center: all the way round, and from beside the things on the
//! ground ([`LOWEST_PITCH`]) to straight above them.
//!
//! Coordinate spaces:
//! - **map**: 2D world points `(x, y)` in tiles, origin at the map's top-left corner, y
//!   towards the map's south; the map spans `0..size`;
//! - **world**: 3D, +Y up; map point `(x, y)` is world `(x, 0, y)` on the ground;
//! - **screen**: physical pixels of the viewport, origin top-left, y down.
//!
//! At its starting yaw the camera looks from above the map's south-east, so the map's
//! north-west corner is at the top of the screen and its south-east corner at the
//! bottom; a larger yaw moves the eye from +z towards +x. `zoom` is screen pixels per
//! world unit across the view; the center (a map point) is kept on the map.
//!
//! The picture snaps to whole pixels (see [`IsoCamera::view`]): panning moves it by whole
//! pixels, and the center shows up to half a pixel off the screen's middle. A picture drawn
//! smaller than the screen has larger ones (see [`IsoCamera::set_grid`]).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

use glam::camera::rh::proj::directx;
use glam::{Affine2, Mat2, Mat3, Mat4, Vec2, Vec3, Vec4, Vec4Swizzles as _};

/// Turn about +Y of the direction the camera looks from, as it starts: from the map's
/// south-east.
pub const START_YAW: f32 = FRAC_PI_4;
/// Angle between the ground and the direction the camera looks along, as it starts.
pub const PITCH: f32 = 0.62; // ~35.5°
/// The least of that angle: from here things show from their side, each standing on the
/// ground's edge. Not quite level, so that every line of sight still meets the ground.
pub const LOWEST_PITCH: f32 = 0.035; // 2°
/// Seen lower than this, the ground is moved as if from here: a pixel up the screen spans
/// ever more of it, and the view would leap across the map.
const LOWEST_PAN_PITCH: f32 = 0.25; // ~14°
/// How far the eye stands back from the center, and the depth range around it (world
/// units); generous for maps of a few hundred tiles.
const EYE_DISTANCE: f32 = 800.0;
const NEAR: f32 = 1.0;
const FAR: f32 = 1600.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IsoCamera {
    /// Map point at the viewport's center.
    center: Vec2,
    /// Screen pixels per world unit.
    zoom: f32,
    viewport: Vec2,
    map: Vec2,
    min_zoom: f32,
    max_zoom: f32,
    /// Turn about +Y of the direction the camera looks from (radians; any value, not
    /// wrapped).
    yaw: f32,
    /// Angle between the ground and the direction it looks along, [`LOWEST_PITCH`] to a
    /// right angle (straight down).
    pitch: f32,
    /// Pixels of the picture drawn by it per screen pixel, across and down (see
    /// [`Self::set_grid`]).
    grid: Vec2,
}

impl IsoCamera {
    /// A camera centered on the map at `zoom`, kept within `min_zoom..=max_zoom`, at
    /// [`START_YAW`] and [`PITCH`].
    pub fn new(map: Vec2, viewport: Vec2, zoom: f32, min_zoom: f32, max_zoom: f32) -> Self {
        let mut camera = Self {
            center: map / 2.0,
            zoom,
            viewport,
            map,
            min_zoom: min_zoom.max(1e-3),
            max_zoom: max_zoom.max(min_zoom),
            yaw: START_YAW,
            pitch: PITCH,
            grid: Vec2::ONE,
        };
        camera.zoom = camera.clamp_zoom_value(zoom);
        camera
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// The camera's turn (see [`Self::set_yaw`]).
    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    /// Turns the camera about the point at the screen's center: `yaw` radians about +Y
    /// (the eye moving from +z towards +x as it grows).
    pub fn set_yaw(&mut self, yaw: f32) {
        if yaw.is_finite() {
            self.yaw = yaw;
        }
    }

    /// How steeply the camera looks down (see [`Self::set_pitch`]).
    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    /// Tilts the camera about the point at the screen's center: `pitch` radians between the
    /// ground and the direction it looks along, kept within [`Self::clamp_pitch`].
    pub fn set_pitch(&mut self, pitch: f32) {
        if pitch.is_finite() {
            self.pitch = Self::clamp_pitch(pitch);
        }
    }

    /// The nearest pitch to `pitch` a camera can have.
    pub fn clamp_pitch(pitch: f32) -> f32 {
        pitch.clamp(LOWEST_PITCH, FRAC_PI_2)
    }

    pub fn viewport(&self) -> Vec2 {
        self.viewport
    }

    /// The picture is drawn with `grid` pixels per screen pixel, across and down, and laid
    /// over the screen: the view snaps to those (see [`Self::view`]).
    pub fn set_grid(&mut self, grid: Vec2) {
        if grid.is_finite() && grid.min_element() > 0.0 {
            self.grid = grid;
        }
    }

    /// Clamps `zoom` to the allowed range.
    pub fn clamp_zoom_value(&self, zoom: f32) -> f32 {
        if zoom.is_finite() {
            zoom.clamp(self.min_zoom, self.max_zoom)
        } else {
            self.min_zoom
        }
    }

    /// Unit vector from the center towards the eye.
    pub fn eye_direction(&self) -> Vec3 {
        Self::eye_direction_at(self.yaw, self.pitch)
    }

    /// Unit vector from the center towards the eye of a camera at `yaw` and `pitch`.
    fn eye_direction_at(yaw: f32, pitch: f32) -> Vec3 {
        Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        )
    }

    /// World → view (right-handed: x right, y up, the camera looking along -z), the eye
    /// snapped across the view to whole pixels: panning then moves the whole picture by
    /// whole pixels, so a picture drawn before can be moved instead of drawn again (the
    /// ground's cache, `shaders/ground.wgsl`).
    pub fn view(&self) -> Mat4 {
        let rotation = self.view_rotation();
        // The eye in view terms: the center turned, stood back towards the viewer (+Z).
        let target = Vec3::new(self.center.x, 0.0, self.center.y);
        let mut eye = rotation.transform_vector3(target) + Vec3::Z * EYE_DISTANCE;
        // Across the view one world unit is `zoom` screen pixels (see `clip_from_world`).
        let pixels = self.grid * self.zoom.max(1e-3);
        eye.x = (eye.x * pixels.x).round() / pixels.x;
        eye.y = (eye.y * pixels.y).round() / pixels.y;
        let mut view = rotation;
        view.w_axis = (-eye).extend(1.0);
        view
    }

    /// The view's rotation alone: world → the lighting frame (+Z towards the viewer).
    pub fn view_rotation(&self) -> Mat4 {
        Self::rotation_at(self.yaw, self.pitch)
    }

    /// The view's rotation of a camera at `yaw` and `pitch`, the same wherever it looks:
    /// world → the lighting frame. Made of the camera's own axes, not of a point looked at
    /// and an up, which say nothing about a camera that looks straight down.
    fn rotation_at(yaw: f32, pitch: f32) -> Mat4 {
        let eye = Self::eye_direction_at(yaw, pitch);
        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        Mat4::from_mat3(Mat3::from_cols(right, eye.cross(right), eye).transpose())
    }

    /// World → clip space (wgpu depth 0..1).
    pub fn clip_from_world(&self) -> Mat4 {
        let half = self.viewport.max(Vec2::ONE) / (2.0 * self.zoom);
        // wgpu's clip space is Direct3D's: depth 0..1, y up.
        directx::orthographic(-half.x, half.x, -half.y, half.y, NEAR, FAR) * self.view()
    }

    /// Where on the screen of `before` (0..1 across and down) the ground was that this camera
    /// shows at a place of its own screen (likewise), told at the ground's height 0: under
    /// an orthographic camera the same for all of it. `None` where the ground is seen too
    /// much from beside to tell.
    pub fn ground_since(&self, before: &Self) -> Option<Affine2> {
        // From the ground's (x, z) to the screen.
        let laid = |camera: &Self| {
            let m = camera.clip_from_world();
            let place = |v: Vec4| Vec2::new(v.x, -v.y) * 0.5;
            Affine2::from_cols(
                place(m.x_axis),
                place(m.z_axis),
                place(m.w_axis) + Vec2::splat(0.5),
            )
        };
        let now = laid(self);
        if now.matrix2.determinant().abs() < 1e-9 {
            return None;
        }
        let since = laid(before) * now.inverse();
        since.is_finite().then_some(since)
    }

    /// Screen position of world point `world`.
    pub fn point_to_screen(&self, world: Vec3) -> Vec2 {
        let clip = self.clip_from_world() * world.extend(1.0);
        let ndc = clip.xy() / clip.w;
        Vec2::new(
            (ndc.x + 1.0) / 2.0 * self.viewport.x,
            (1.0 - ndc.y) / 2.0 * self.viewport.y,
        )
    }

    /// The line of sight under screen position `screen`: a point on the camera's plane
    /// (far above the map) and the unit direction the camera looks along, down.
    pub fn screen_ray(&self, screen: Vec2) -> (Vec3, Vec3) {
        let size = self.viewport.max(Vec2::ONE);
        let ndc = Vec2::new(screen.x / size.x * 2.0 - 1.0, 1.0 - screen.y / size.y * 2.0);
        let half = size / (2.0 * self.zoom);
        let world_from_view = self.view().inverse();
        let origin =
            world_from_view.transform_point3(Vec3::new(ndc.x * half.x, ndc.y * half.y, 0.0));
        (origin, -self.eye_direction())
    }

    /// The map point at the viewport's center.
    pub fn center(&self) -> Vec2 {
        self.center
    }

    /// Centers the view on map point `map`, kept on the map.
    pub fn look_at(&mut self, map: Vec2) {
        if map.is_finite() {
            self.center = map;
            self.clamp_center();
        }
    }

    /// Moves the view so the ground follows a pointer drag of `delta` screen pixels (up and
    /// down only in part when seen from beside, see [`Self::map_offset`]).
    pub fn pan_screen(&mut self, delta: Vec2) {
        self.center -= self.map_offset(delta);
        self.clamp_center();
    }

    /// How far apart on the map (at height 0) two points `delta` screen pixels apart lie,
    /// for moving the view: below [`LOWEST_PAN_PITCH`] as if seen from there.
    pub fn map_offset(&self, delta: Vec2) -> Vec2 {
        let axes = Self::ground_axes_at(self.yaw, self.pitch.max(LOWEST_PAN_PITCH));
        axes.inverse() * delta / self.zoom.max(1e-3)
    }

    /// Where a unit step along the map's x (first column) and y (second) goes on the screen
    /// of a camera at `yaw` and `pitch`: the x right and y down, for a zoom of one pixel per
    /// world unit.
    pub fn ground_axes_at(yaw: f32, pitch: f32) -> Mat2 {
        let rotation = Self::rotation_at(yaw, pitch);
        let axis = |step: Vec3| {
            let across = rotation.transform_vector3(step);
            Vec2::new(across.x, -across.y)
        };
        Mat2::from_cols(axis(Vec3::X), axis(Vec3::Z))
    }

    /// `point` moved to the nearest one on the map.
    pub fn clamp_to_map(&self, point: Vec2) -> Vec2 {
        point.clamp(Vec2::ZERO, self.map.max(Vec2::ZERO))
    }

    /// Sets the zoom while the map point under `anchor` (screen pixels) stays put, as
    /// far as the map's edges allow (and seen from beside, [`Self::map_offset`]).
    pub fn zoom_at(&mut self, anchor: Vec2, zoom: f32) {
        let from_center = anchor - self.viewport / 2.0;
        let before = self.map_offset(from_center);
        self.zoom = self.clamp_zoom_value(zoom);
        self.center += before - self.map_offset(from_center);
        self.clamp_center();
    }

    /// The viewport changed size (physical pixels).
    pub fn set_viewport(&mut self, viewport: Vec2) {
        self.viewport = viewport;
    }

    /// Sets the zooms allowed from now on; the zoom itself follows with the next
    /// [`Self::zoom_at`].
    pub fn set_zoom_range(&mut self, min_zoom: f32, max_zoom: f32) {
        self.min_zoom = min_zoom.max(1e-3);
        self.max_zoom = max_zoom.max(self.min_zoom);
    }

    fn clamp_center(&mut self) {
        self.center = self.clamp_to_map(self.center);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl IsoCamera {
        /// Screen position of map point `map` (at height 0).
        fn map_to_screen(&self, map: Vec2) -> Vec2 {
            self.point_to_screen(Vec3::new(map.x, 0.0, map.y))
        }

        /// The map point at height 0 under screen position `screen`.
        fn screen_to_world(&self, screen: Vec2) -> Vec2 {
            let (origin, forward) = self.screen_ray(screen);
            let ground = origin + forward * (-origin.y / forward.y);
            Vec2::new(ground.x, ground.z)
        }
    }

    const MAP: Vec2 = Vec2::new(120.0, 120.0);
    const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
    /// How far the picture may sit off where it would without snapping to whole pixels
    /// (pixels; see `IsoCamera::view`).
    const SNAP: f32 = 0.5 + 1e-3;

    fn camera() -> IsoCamera {
        IsoCamera::new(MAP, VIEW, 48.0, 20.0, 96.0)
    }

    #[test]
    fn the_center_is_mid_screen_and_points_round_trip() {
        let camera = camera();
        assert!(
            camera
                .map_to_screen(MAP / 2.0)
                .abs_diff_eq(VIEW / 2.0, SNAP)
        );
        for point in [
            Vec2::new(10.0, 80.0),
            Vec2::new(60.5, 59.0),
            Vec2::new(100.0, 3.0),
        ] {
            let back = camera.screen_to_world(camera.map_to_screen(point));
            assert!(back.abs_diff_eq(point, 1e-3), "{point} -> {back}");
        }
    }

    #[test]
    fn the_map_shows_as_a_diamond_north_west_up() {
        let mut camera = camera();
        camera.zoom_at(VIEW / 2.0, 20.0);
        let screen = |x: f32, y: f32| camera.map_to_screen(Vec2::new(x, y));
        let (north_west, south_east) = (screen(0.0, 0.0), screen(120.0, 120.0));
        let (north_east, south_west) = (screen(120.0, 0.0), screen(0.0, 120.0));
        assert!(north_west.y < north_east.y && north_west.y < south_west.y);
        assert!(south_east.y > north_east.y && south_east.y > south_west.y);
        assert!(north_east.x > south_west.x);
        // Left and right corners level; top and bottom on the center line.
        assert!((north_east.y - south_west.y).abs() < 1e-2);
        assert!((north_west.x - south_east.x).abs() < 1e-2);
        // Foreshortened: the diamond is wider than tall by 1 / sin(pitch).
        let ratio = (north_east.x - south_west.x) / (south_east.y - north_west.y);
        assert!((ratio - 1.0 / PITCH.sin()).abs() < 1e-3, "{ratio}");
    }

    #[test]
    fn zooming_keeps_the_anchor_and_panning_follows_the_drag() {
        let mut camera = camera();
        let anchor = Vec2::new(700.0, 400.0);
        let under = camera.screen_to_world(anchor);
        // In many small steps, as the wheel's smooth zoom goes: nothing adds up. The picture
        // snaps to whole pixels before and after, and one up the screen spans more ground.
        for step in 1..=22 {
            camera.zoom_at(anchor, 48.0 + step as f32);
        }
        assert_eq!(camera.zoom(), 70.0);
        let pixel = Vec2::new(1.0, 1.0 / PITCH.sin()).length() * (1.0 / 48.0 + 1.0 / 70.0);
        let off = camera.screen_to_world(anchor).distance(under);
        assert!(off < SNAP * pixel, "{off}");
        // A drag moves the ground with the pointer.
        let grabbed = camera.screen_to_world(anchor);
        camera.pan_screen(Vec2::new(50.0, -30.0));
        let now = camera.map_to_screen(grabbed);
        assert!(
            now.abs_diff_eq(anchor + Vec2::new(50.0, -30.0), 1e-2),
            "{now}"
        );
        // Limits.
        camera.zoom_at(anchor, 1000.0);
        assert_eq!(camera.zoom(), 96.0);
        assert_eq!(camera.clamp_zoom_value(f32::NAN), 20.0);
        camera.set_zoom_range(30.0, 60.0);
        camera.zoom_at(anchor, 1000.0);
        assert_eq!(camera.zoom(), 60.0);
        camera.zoom_at(anchor, 1.0);
        assert_eq!(camera.zoom(), 30.0);
    }

    #[test]
    fn the_ground_axes_tell_screen_steps_and_map_steps() {
        let mut camera = camera();
        for yaw in [START_YAW, 1.3, 4.0] {
            camera.set_yaw(yaw);
            let step = Vec2::new(3.0, -2.0);
            let axes = IsoCamera::ground_axes_at(camera.yaw(), camera.pitch());
            let on_screen = axes * step * camera.zoom();
            let middle = MAP / 2.0;
            let seen = camera.map_to_screen(middle + step) - camera.map_to_screen(middle);
            assert!(seen.abs_diff_eq(on_screen, 1e-2), "{seen} {on_screen}");
            assert!(camera.map_offset(on_screen).abs_diff_eq(step, 1e-3));
        }
        assert_eq!(
            camera.clamp_to_map(Vec2::new(-3.0, 500.0)),
            Vec2::new(0.0, 120.0)
        );
    }

    #[test]
    fn panning_moves_the_picture_by_whole_pixels() {
        let mut camera = camera();
        camera.set_yaw(0.7);
        let point = Vec3::new(33.3, 1.7, 81.9);
        let before = camera.point_to_screen(point);
        let clip_before = camera.clip_from_world();
        for step in [Vec2::new(0.37, -1.21), Vec2::new(-5.003, 0.011)] {
            camera.look_at(camera.center() + step);
            let moved = camera.point_to_screen(point) - before;
            assert!(moved.abs_diff_eq(moved.round(), 2e-3), "{moved}");
            assert!(moved.length() > 1.0);
            // Only the translation changes: a pan is a shift of the whole picture.
            let clip = camera.clip_from_world();
            for axis in 0..3 {
                assert!(clip.col(axis).abs_diff_eq(clip_before.col(axis), 1e-6));
            }
        }
    }

    #[test]
    fn the_center_stays_on_the_map() {
        let mut camera = camera();
        camera.look_at(Vec2::new(-50.0, 500.0));
        assert!(
            camera
                .screen_to_world(VIEW / 2.0)
                .abs_diff_eq(Vec2::new(0.0, 120.0), 2.0 * SNAP / camera.zoom())
        );
        camera.pan_screen(Vec2::new(-10_000.0, 0.0));
        let center = camera.screen_to_world(VIEW / 2.0);
        let slack = 2.0 * SNAP / camera.zoom();
        assert!(center.x >= -slack && center.x <= 120.0 + slack && center.y <= 120.0 + slack);
    }

    #[test]
    fn the_view_rotation_turns_the_eye_direction_towards_the_viewer() {
        let mut camera = camera();
        for yaw in [START_YAW, 2.0, -1.0, 5.5] {
            camera.set_yaw(yaw);
            let rotation = camera.view_rotation();
            let towards_eye = rotation.transform_vector3(camera.eye_direction());
            assert!(towards_eye.abs_diff_eq(Vec3::Z, 1e-5), "{towards_eye}");
            // A model turned by the yaw faces the viewer: its front lies along the eye's
            // ground direction.
            let front = Mat4::from_rotation_y(camera.yaw()).transform_vector3(Vec3::Z);
            let eye = camera.eye_direction();
            assert!(front.abs_diff_eq(Vec3::new(eye.x, 0.0, eye.z).normalize(), 1e-5));
        }
    }

    #[test]
    fn tilting_shows_things_from_straight_above_to_beside_them() {
        let mut camera = camera();
        let foot = Vec3::new(60.0, 0.0, 60.0);
        // The top of what stands on the center, and a point on the ground a step nearer.
        let (top, near) = (foot + Vec3::Y, foot + Vec3::new(1.0, 0.0, 1.0));
        let seen = |camera: &IsoCamera, point: Vec3| {
            (camera.point_to_screen(point) - camera.point_to_screen(foot)) / camera.zoom()
        };
        // Straight above: its top hides its foot, and the ground keeps its true size.
        camera.set_pitch(10.0);
        assert_eq!(camera.pitch(), FRAC_PI_2);
        assert!(seen(&camera, top).abs_diff_eq(Vec2::ZERO, 1e-3));
        assert!(seen(&camera, near).abs_diff_eq(Vec2::new(0.0, 2.0_f32.sqrt()), 1e-3));
        // Beside: it stands at its true height, and the ground is all but a line.
        camera.set_pitch(-10.0);
        assert_eq!(camera.pitch(), LOWEST_PITCH);
        assert!(seen(&camera, top).abs_diff_eq(Vec2::new(0.0, -1.0), 1e-3));
        assert!(seen(&camera, near).y < 0.06);
        camera.set_pitch(f32::NAN);
        assert_eq!(camera.pitch(), LOWEST_PITCH);
        // Points still round trip, and a drag up the screen does not leap over the map.
        let anchor = Vec2::new(960.0, 545.0);
        let back = camera.screen_to_world(anchor);
        let shown = camera.point_to_screen(Vec3::new(back.x, 0.0, back.y));
        assert!(shown.abs_diff_eq(anchor, 1e-1), "{shown}");
        let center = camera.center();
        camera.pan_screen(Vec2::new(0.0, 48.0));
        assert!(center.distance(camera.center()) < 5.0);
    }

    #[test]
    fn turning_keeps_the_center_and_turns_the_map_about_it() {
        let mut camera = camera();
        camera.look_at(Vec2::new(40.0, 70.0));
        let point = Vec2::new(46.0, 70.0);
        let before = camera.map_to_screen(point) - VIEW / 2.0;
        camera.set_yaw(START_YAW + std::f32::consts::PI);
        // The center stays mid screen; a point beside it swings to the other side.
        assert!(
            camera
                .screen_to_world(VIEW / 2.0)
                .abs_diff_eq(Vec2::new(40.0, 70.0), 2.0 * SNAP / camera.zoom())
        );
        let after = camera.map_to_screen(point) - VIEW / 2.0;
        assert!(
            after.abs_diff_eq(-before, 2.0 * SNAP),
            "{before} -> {after}"
        );
        // Points still round trip, and a drag still moves the ground with the pointer.
        camera.set_yaw(1.3);
        let anchor = Vec2::new(700.0, 400.0);
        let grabbed = camera.screen_to_world(anchor);
        assert!(camera.map_to_screen(grabbed).abs_diff_eq(anchor, 1e-2));
        camera.pan_screen(Vec2::new(50.0, -30.0));
        let now = camera.map_to_screen(grabbed);
        assert!(
            now.abs_diff_eq(anchor + Vec2::new(50.0, -30.0), 1e-2),
            "{now}"
        );
        // Rays look along the eye, down.
        let (_, forward) = camera.screen_ray(anchor);
        assert!(forward.abs_diff_eq(-IsoCamera::eye_direction_at(1.3, PITCH), 1e-6));
        // Nonsense keeps the turn.
        camera.set_yaw(f32::NAN);
        assert_eq!(camera.yaw(), 1.3);
    }

    #[test]
    fn a_smaller_picture_snaps_to_its_own_pixels() {
        let mut camera = camera();
        let grid = Vec2::new(0.5, 0.6);
        camera.set_grid(grid);
        let at = |camera: &IsoCamera| {
            let clip = camera.clip_from_world() * Vec4::new(1.0, 0.0, 1.0, 1.0);
            clip.xy() * camera.viewport() * grid / 2.0
        };
        let before = at(&camera);
        for step in 1..20 {
            camera.pan_screen(Vec2::new(0.37, 0.53) * step as f32);
            let moved = at(&camera) - before;
            assert!(
                (moved - moved.round()).abs().max_element() < 0.01,
                "{moved}"
            );
        }
    }

    #[test]
    fn it_tells_where_the_ground_was_on_the_screen_before() {
        let before = camera();
        let mut now = before;
        now.set_yaw(before.yaw() + 0.3);
        now.zoom_at(Vec2::new(200.0, 100.0), before.zoom() * 1.4);
        let since = now.ground_since(&before).unwrap();
        for point in [Vec3::new(3.0, 0.0, 4.0), Vec3::new(7.5, 0.0, 1.0)] {
            let share = |camera: &IsoCamera| camera.point_to_screen(point) / camera.viewport();
            let told = since.transform_point2(share(&now));
            assert!(told.abs_diff_eq(share(&before), 1e-3), "{told}");
        }
        let still = before.ground_since(&before).unwrap();
        assert!(still.abs_diff_eq(Affine2::IDENTITY, 1e-4));
    }
}
