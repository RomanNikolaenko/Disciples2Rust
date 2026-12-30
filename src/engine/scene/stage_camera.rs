//! A still perspective camera over a stage whose picture was drawn beforehand: figures
//! drawn through it stand where the picture's own camera would have shown them.
//!
//! Coordinate spaces:
//! - **stage**: 3D world units, +X to the picture's right, +Y up, +Z towards the viewer;
//! - **screen**: physical pixels of the viewport, origin top-left, y down.
//!
//! The picture may be larger than the viewport or smaller (see [`StageCamera::picture`]):
//! the camera's field of view always spans the whole picture.

use glam::camera::rh::proj::directx;
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4, Vec4Swizzles as _};

use crate::engine::ui::geometry::Rect;

/// The depths drawn, world units from the eye.
const NEAR: f32 = 0.5;
const FAR: f32 = 60.0;

/// How a stage's picture was drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    /// Where its camera stood; it looked along -Z.
    pub eye: Vec3,
    /// How far down it looked, and its vertical field of view (degrees).
    pub pitch: f32,
    pub fov: f32,
    /// The picture's width to its height.
    pub aspect: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageCamera {
    stage: Stage,
    /// Where the whole picture lies on screen (physical pixels).
    picture: Rect,
    viewport: Vec2,
}

impl StageCamera {
    /// `stage`'s picture laid over the whole viewport, its middle in the middle: what
    /// does not fit is cut off.
    pub fn covering(stage: Stage, viewport: Vec2) -> Self {
        let viewport = viewport.max(Vec2::ONE);
        let height = viewport.y.max(viewport.x / stage.aspect);
        let size = Vec2::new(height * stage.aspect, height);
        let corner = (viewport - size) / 2.0;
        let picture = Rect::new(corner.x, corner.y, size.x, size.y);
        Self::showing(stage, picture, viewport)
    }

    /// `stage`'s picture drawn at `picture`.
    pub fn showing(stage: Stage, picture: Rect, viewport: Vec2) -> Self {
        Self {
            stage,
            picture,
            viewport: viewport.max(Vec2::ONE),
        }
    }

    /// Where the whole picture lies on screen.
    pub fn picture(&self) -> Rect {
        self.picture
    }

    /// The view's rotation: stage → the lighting frame (+Z towards the viewer).
    pub fn view_rotation(&self) -> Mat4 {
        let (sin, cos) = self.stage.pitch.to_radians().sin_cos();
        let back = Vec3::new(0.0, sin, cos);
        let axes = Mat3::from_cols(Vec3::X, back.cross(Vec3::X), back);
        Mat4::from_mat3(axes.transpose())
    }

    /// Stage → the viewport's clip space (wgpu depth 0..1).
    pub fn clip_from_world(&self) -> Mat4 {
        let fov = self.stage.fov.to_radians();
        let aspect = self.picture.w / self.picture.h.max(1.0);
        let view = self.view_rotation() * Mat4::from_translation(-self.stage.eye);
        // From the picture's clip space to the viewport's: a scale and a shift that hold
        // whatever the point's w.
        let size = Vec2::new(self.picture.w, self.picture.h) / self.viewport;
        let middle = Vec2::new(
            self.picture.x + self.picture.w / 2.0,
            self.picture.y + self.picture.h / 2.0,
        ) / self.viewport;
        let fit =
            Mat4::from_translation(Vec3::new(middle.x * 2.0 - 1.0, 1.0 - middle.y * 2.0, 0.0))
                * Mat4::from_scale(Vec3::new(size.x, size.y, 1.0));
        fit * directx::perspective(fov, aspect, NEAR, FAR) * view
    }

    /// Screen position of the stage's point `world` (in front of the eye).
    pub fn point_to_screen(&self, world: Vec3) -> Vec2 {
        let clip = self.clip_from_world() * world.extend(1.0);
        let ndc = clip.xy() / clip.w.max(1e-3);
        Vec2::new(ndc.x + 1.0, 1.0 - ndc.y) / 2.0 * self.viewport
    }

    /// The point of the ground (height 0) seen at a screen position; `None` above the
    /// horizon.
    pub fn ground_at(&self, screen: Vec2) -> Option<Vec3> {
        let half = (self.stage.fov.to_radians() / 2.0).tan();
        let middle = Vec2::new(
            self.picture.x + self.picture.w / 2.0,
            self.picture.y + self.picture.h / 2.0,
        );
        let at = (screen - middle) * 2.0 / self.picture.h.max(1.0) * half;
        let ahead = Vec4::new(at.x, -at.y, -1.0, 0.0);
        let way = (self.view_rotation().transpose() * ahead).xyz();
        (way.y < -1e-4).then(|| self.stage.eye - way * (self.stage.eye.y / way.y))
    }

    /// Pixels a world unit across the view takes at `world`.
    pub fn scale_at(&self, world: Vec3) -> f32 {
        let depth = -(self.view_rotation() * (world - self.stage.eye).extend(0.0)).z;
        let half = (self.stage.fov.to_radians() / 2.0).tan();
        self.picture.h / (2.0 * half * depth.max(NEAR))
    }

    /// Where a circle of `radius` on the ground about `middle` shows (its bounds).
    pub fn ground_circle(&self, middle: Vec3, radius: f32) -> Rect {
        let at = self.point_to_screen(middle);
        let across = radius * self.scale_at(middle);
        let far = self.point_to_screen(middle - Vec3::Z * radius);
        let near = self.point_to_screen(middle + Vec3::Z * radius);
        Rect::new(at.x - across, far.y, 2.0 * across, near.y - far.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: Stage = Stage {
        eye: Vec3::new(0.0, 2.6, 8.0),
        pitch: 15.0,
        fov: 39.1,
        aspect: 16.0 / 9.0,
    };

    #[test]
    fn the_picture_covers_every_window() {
        for viewport in [
            Vec2::new(1920.0, 1080.0),
            Vec2::new(2560.0, 1080.0),
            Vec2::new(1280.0, 1024.0),
        ] {
            let Rect { x, y, w, h } = StageCamera::covering(STAGE, viewport).picture();
            assert!(x <= 0.0 && y <= 0.0);
            assert!(x + w >= viewport.x - 0.01 && y + h >= viewport.y - 0.01);
            assert!((w / h - STAGE.aspect).abs() < 1e-4);
        }
    }

    #[test]
    fn points_show_where_the_picture_s_camera_saw_them() {
        let camera = StageCamera::covering(STAGE, Vec2::new(1920.0, 1080.0));
        // What it looks straight at is the picture's middle.
        let (sin, cos) = STAGE.pitch.to_radians().sin_cos();
        let ahead = STAGE.eye - Vec3::new(0.0, sin, cos) * 5.0;
        let middle = Vec2::new(960.0, 540.0);
        assert!(camera.point_to_screen(ahead).abs_diff_eq(middle, 0.01));
        // Right is right, up is up, and the nearer the lower on the ground.
        assert!(camera.point_to_screen(ahead + Vec3::X).x > middle.x);
        assert!(camera.point_to_screen(ahead + Vec3::Y).y < middle.y);
        let [far, near] = [-2.0, 2.0].map(|z| camera.point_to_screen(Vec3::Z * z));
        assert!(far.y < near.y);
        // The top of the picture is half the field of view above its middle.
        let up = (STAGE.fov / 2.0).to_radians().tan() * 5.0;
        let top = camera.point_to_screen(ahead + Vec3::new(0.0, cos, -sin) * up);
        assert!(top.abs_diff_eq(Vec2::new(960.0, 0.0), 0.05), "{top}");
    }

    #[test]
    fn a_point_of_the_ground_is_found_where_it_shows() {
        let viewport = Vec2::new(1902.0, 1033.0);
        let camera = StageCamera::covering(STAGE, viewport);
        for point in [
            Vec3::ZERO,
            Vec3::new(1.5, 0.0, -2.0),
            Vec3::new(-2.0, 0.0, 1.0),
        ] {
            let found = camera.ground_at(camera.point_to_screen(point)).unwrap();
            assert!(found.abs_diff_eq(point, 1e-3), "{found}");
        }
        assert_eq!(camera.ground_at(Vec2::new(900.0, 0.0)), None, "the sky");
    }

    #[test]
    fn a_moved_picture_takes_its_figures_along() {
        let viewport = Vec2::new(1920.0, 1080.0);
        let whole = StageCamera::covering(STAGE, viewport);
        let part = StageCamera::showing(STAGE, Rect::new(300.0, 200.0, 960.0, 540.0), viewport);
        for point in [Vec3::ZERO, Vec3::new(1.5, 0.7, -2.0)] {
            let expected = whole.point_to_screen(point) / 2.0 + Vec2::new(300.0, 200.0);
            assert!(part.point_to_screen(point).abs_diff_eq(expected, 0.01));
        }
        let halved = part.scale_at(Vec3::ZERO) * 2.0;
        assert!((halved - whole.scale_at(Vec3::ZERO)).abs() < 0.01);
    }

    #[test]
    fn a_unit_across_takes_the_pixels_it_says() {
        let camera = StageCamera::covering(STAGE, Vec2::new(1920.0, 1080.0));
        for point in [Vec3::ZERO, Vec3::new(-2.0, 0.0, 2.5)] {
            let [a, b] = [point, point + Vec3::X].map(|at| camera.point_to_screen(at));
            assert!((b.x - a.x - camera.scale_at(point)).abs() < 0.01);
            let circle = camera.ground_circle(point, 1.0);
            assert!(circle.h > 0.0 && circle.h < circle.w, "seen from the side");
            assert!(circle.contains(a.x, a.y));
        }
    }
}
