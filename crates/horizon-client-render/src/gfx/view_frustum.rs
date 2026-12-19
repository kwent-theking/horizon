//! The camera's view frustum, as camera-relative clip planes.

use super::world_warp::WorldWarp;
use glam::{Vec3, Vec4};

/// Camera-relative clip planes (`Frustum`).
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    pub(super) planes: [Vec4; 6],
    /// The world warp the world is drawn with (`world_warp`): each test bends its box or point
    /// first, so what is culled matches what the shaders draw.
    pub(super) warp: Option<WorldWarp>,
}
impl Frustum {
    /// The same planes, testing what `warp` bends.
    pub fn warped(self, warp: Option<WorldWarp>) -> Self {
        Self {
            warp: warp.filter(WorldWarp::is_valid),
            ..self
        }
    }
    fn bent(&self, min: Vec3, max: Vec3) -> (Vec3, Vec3) {
        match &self.warp {
            Some(w) => w.envelope(min, max),
            None => (min, max),
        }
    }
    /// The camera-relative box `min..max` as six planes, each facing in.
    pub fn boxed(min: Vec3, max: Vec3) -> Self {
        let axis = |i: usize| Vec3::AXES[i].extend(0.0);
        let planes = std::array::from_fn(|i| match i % 2 {
            0 => axis(i / 2) + Vec4::W * -min[i / 2],
            _ => -axis(i / 2) + Vec4::W * max[i / 2],
        });
        Self { planes, warp: None }
    }
    /// Evaluates one plane against the box corner chosen by each plane normal's sign
    /// (`positive_for_ge == true` picks `max` for `n >= 0`, `false` picks `min` for `n >= 0`).
    /// Matches `p.truncate().dot(v) + p.w` and the former 4-lane formula bit-for-bit.
    #[inline(always)]
    fn eval_box(p: Vec4, min: Vec3, max: Vec3, positive_for_ge: bool) -> f32 {
        let (vx, vy, vz) = if positive_for_ge {
            (
                if p.x >= 0.0 { max.x } else { min.x },
                if p.y >= 0.0 { max.y } else { min.y },
                if p.z >= 0.0 { max.z } else { min.z },
            )
        } else {
            (
                if p.x >= 0.0 { min.x } else { max.x },
                if p.y >= 0.0 { min.y } else { max.y },
                if p.z >= 0.0 { min.z } else { max.z },
            )
        };
        (((p.x * vx) + (p.y * vy)) + (p.z * vz)) + p.w
    }
    /// Evaluates one plane at `point` with the same arithmetic order as the former 4-lane path.
    #[inline(always)]
    fn eval_point(p: Vec4, point: Vec3) -> f32 {
        (((p.x * point.x) + (p.y * point.y)) + (p.z * point.z)) + p.w
    }
    /// Whether the camera-relative box `min..max` is at least partly inside.
    #[inline]
    pub fn intersects(&self, min: Vec3, max: Vec3) -> bool {
        let (min, max) = self.bent(min, max);
        !self
            .planes
            .iter()
            .any(|&p| Self::eval_box(p, min, max, true) < 0.0)
    }
    /// Whether a camera-relative sphere is at least partly inside. Frustum
    /// planes are normalized, so each test needs only one dot product and a
    /// radius comparison.
    #[inline]
    pub fn intersects_sphere(&self, center: Vec3, radius: f32) -> bool {
        if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
            return true;
        }
        if let Some(w) = &self.warp {
            let (min, max) = w.envelope(center - radius, center + radius);
            return self.warped(None).intersects(min, max);
        }
        let limit = -radius;
        !self
            .planes
            .iter()
            .any(|&p| Self::eval_point(p, center) < limit)
    }
    /// Depth clip planes alone: X/Y projection jitter cannot change this test.
    /// Retaining side-of-screen geometry makes this safe before TAA selects a phase.
    #[inline]
    pub fn intersects_depth(&self, min: Vec3, max: Vec3) -> bool {
        if !min.is_finite() || !max.is_finite() || !min.cmple(max).all() {
            return true;
        }
        let (min, max) = self.bent(min, max);
        !self.planes[4..]
            .iter()
            .any(|&p| Self::eval_box(p, min, max, true) < 0.0)
    }
    /// Whether the camera-relative box `min..max` is entirely inside. Then
    /// `intersects` accepts every box within it: each plane's distance only
    /// grows from this box's nearest corner to the inner box's farthest, and
    /// rounding keeps that order.
    #[inline]
    pub fn contains(&self, min: Vec3, max: Vec3) -> bool {
        let (min, max) = self.bent(min, max);
        self.planes
            .iter()
            .all(|&p| Self::eval_box(p, min, max, false) >= 0.0)
    }
    /// Whether the camera-relative `point` is on or inside every plane (vanilla's
    /// `Frustum.pointInFrustum`). A point that is not finite is kept: a test that cannot
    /// tell must not hide the particle. The particles' test drops one first, as vanilla's
    /// comparisons do (`particles::view_cull::in_view`).
    #[inline]
    pub fn contains_point(&self, point: Vec3) -> bool {
        if !point.is_finite() {
            return true;
        }
        let point = self.warp.map_or(point, |w| w.point(point));
        self.planes
            .iter()
            .all(|&p| Self::eval_point(p, point) >= 0.0)
    }
    /// The same frustum seen from a camera moved `blocks` back along the view direction
    /// (vanilla's `Frustum.offset`): the sides open up near the camera and the near plane
    /// moves behind it, so what sits just behind or beside the camera stays inside.
    ///
    /// The view direction is the normal of the depth planes (the two are opposite), signed
    /// towards where the side planes point. A frustum that has no direction to pull along
    /// comes back unchanged: a box with no depth planes (the shadow pass's), and a box whose
    /// sides are parallel to the view direction (an orthographic projection), where the side
    /// normals cancel and say nothing about which way is forward.
    pub fn pulled_back(&self, blocks: f32) -> Frustum {
        let sides: Vec3 = self.planes[..4].iter().map(|p| p.truncate()).sum();
        let depth = self.planes[4].truncate();
        let along = depth.dot(sides);
        // A perspective frustum's four side normals each lean forward, so this is well above 1.
        if along.abs() < 1.0e-3 {
            return *self;
        }
        let toward_sides = if along > 0.0 { depth } else { -depth };
        let axis = toward_sides.normalize_or_zero();
        let mut planes = self.planes;
        for plane in &mut planes {
            plane.w += blocks * plane.truncate().dot(axis);
        }
        Frustum { planes, ..*self }
    }
    /// The frustum of a camera-relative `view_proj`, for tests and benchmarks.
    #[doc(hidden)]
    pub fn from_view_projection(view_proj: glam::Mat4) -> Frustum {
        Frustum {
            planes: super::frustum(view_proj),
            warp: None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{Frustum, Vec3};
    use crate::gfx::world_projection;
    use glam::Mat4;

    const FOV: f32 = 70.0;
    const ASPECT: f32 = 16.0 / 9.0;
    const FAR: f32 = 512.0;
    const EPS: f32 = 0.01;

    fn looking_down_minus_z() -> Frustum {
        Frustum::from_view_projection(world_projection(FOV, ASPECT, FAR))
    }

    fn tangents() -> (f32, f32) {
        let up = (FOV / 2.0).to_radians().tan();
        (up * ASPECT, up)
    }

    /// Each of the six planes of the unmoved frustum, a point just inside and one just outside,
    /// from the field of view worked out by hand.
    #[test]
    fn a_point_is_inside_only_within_all_six_planes() {
        let view = looking_down_minus_z();
        let (tan_x, tan_y) = tangents();
        let depth = 10.0;
        let inside = [
            Vec3::new(0.0, 0.0, -depth),
            Vec3::new(depth * tan_x - EPS, 0.0, -depth),
            Vec3::new(-(depth * tan_x - EPS), 0.0, -depth),
            Vec3::new(0.0, depth * tan_y - EPS, -depth),
            Vec3::new(0.0, -(depth * tan_y - EPS), -depth),
            Vec3::new(0.0, 0.0, -0.06),
            Vec3::new(0.0, 0.0, -(FAR - 0.1)),
        ];
        let outside = [
            Vec3::new(depth * tan_x + EPS, 0.0, -depth),
            Vec3::new(-(depth * tan_x + EPS), 0.0, -depth),
            Vec3::new(0.0, depth * tan_y + EPS, -depth),
            Vec3::new(0.0, -(depth * tan_y + EPS), -depth),
            Vec3::new(0.0, 0.0, -0.04),
            Vec3::new(0.0, 0.0, -(FAR + 0.1)),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 0.0),
        ];
        for p in inside {
            assert!(view.contains_point(p), "{p} should be inside");
        }
        for p in outside {
            assert!(!view.contains_point(p), "{p} should be outside");
        }
        assert!(view.contains_point(Vec3::NAN), "an unknown point is kept");
    }

    /// Camera 3 blocks back: its apex is at z = 3, so the sides open by 3 * tan, the near
    /// plane is at z = 3 - 0.05 and the far plane at z = 3 - FAR.
    #[test]
    fn pulling_the_camera_back_moves_every_plane() {
        let (tan_x, tan_y) = tangents();
        let back = looking_down_minus_z().pulled_back(3.0);
        let inside = [
            Vec3::new(0.0, 0.0, 2.9),
            Vec3::new(3.0 * tan_x - EPS, 0.0, 0.0),
            Vec3::new(-(3.0 * tan_x - EPS), 0.0, 0.0),
            Vec3::new(0.0, 3.0 * tan_y - EPS, 0.0),
            Vec3::new(0.0, -(3.0 * tan_y - EPS), 0.0),
            Vec3::new(0.0, 0.0, 3.0 - FAR + 0.1),
        ];
        let outside = [
            Vec3::new(0.0, 0.0, 3.0),
            Vec3::new(3.0 * tan_x + EPS, 0.0, 0.0),
            Vec3::new(-(3.0 * tan_x + EPS), 0.0, 0.0),
            Vec3::new(0.0, 3.0 * tan_y + EPS, 0.0),
            Vec3::new(0.0, -(3.0 * tan_y + EPS), 0.0),
            Vec3::new(0.0, 0.0, 3.0 - FAR - 0.1),
        ];
        for p in inside {
            assert!(back.contains_point(p), "{p} should be inside");
        }
        for p in outside {
            assert!(!back.contains_point(p), "{p} should be outside");
        }
        // The unmoved frustum does not have the point that only the offset one has.
        assert!(!looking_down_minus_z().contains_point(Vec3::new(0.0, 0.0, 2.9)));
        // An offset of nothing changes no verdict.
        let same = looking_down_minus_z();
        let unmoved = same.pulled_back(0.0);
        for p in [
            Vec3::new(1.0, 2.0, -3.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(40.0, 0.0, -5.0),
        ] {
            assert_eq!(same.contains_point(p), unmoved.contains_point(p));
        }
    }

    /// The offset follows the camera's own view direction, whatever way it looks.
    #[test]
    fn the_offset_is_along_the_view_direction() {
        for (yaw, pitch) in [(0.3_f32, 0.0_f32), (2.0, -0.5), (-1.2, 0.9), (3.0, 1.2)] {
            let pose = Mat4::from_rotation_x(pitch) * Mat4::from_rotation_y(yaw);
            let view = Frustum::from_view_projection(world_projection(FOV, ASPECT, FAR) * pose);
            let forward = pose.inverse().transform_vector3(-Vec3::Z);
            let back = view.pulled_back(3.0);
            assert!(
                back.contains_point(forward * -2.9),
                "{yaw} {pitch}: 2.9 behind"
            );
            assert!(
                !back.contains_point(forward * -3.0),
                "{yaw} {pitch}: 3 behind"
            );
            assert!(
                !view.contains_point(forward * -2.9),
                "{yaw} {pitch}: unmoved"
            );
            assert!(back.contains_point(forward * 20.0) && view.contains_point(forward * 20.0));
        }
    }

    /// An orthographic box has no apex to pull back from: its side normals cancel, so there is
    /// no direction, and the frustum must come back as it was.
    #[test]
    fn an_orthographic_frustum_stays_where_it_is() {
        let ortho =
            Frustum::from_view_projection(Mat4::orthographic_rh(-8.0, 8.0, -4.5, 4.5, 100.0, 0.05));
        let moved = ortho.pulled_back(3.0);
        for p in [
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.0, 0.0, -9.0),
            Vec3::new(7.9, 4.4, -9.0),
            Vec3::new(8.1, 0.0, -9.0),
            Vec3::new(0.0, 0.0, -101.0),
        ] {
            assert_eq!(ortho.contains_point(p), moved.contains_point(p), "{p}");
        }
    }

    /// The shadow pass's box has no depth planes, so no direction: it must not move.
    #[test]
    fn a_frustum_without_depth_planes_stays_where_it_is() {
        let mut flat = looking_down_minus_z();
        flat.planes[4] = glam::Vec4::W;
        flat.planes[5] = glam::Vec4::W;
        let moved = flat.pulled_back(3.0);
        for p in [
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.0, 0.0, -9.0),
            Vec3::new(80.0, 0.0, -9.0),
        ] {
            assert_eq!(flat.contains_point(p), moved.contains_point(p));
        }
    }

    /// Reference 4-lane evaluators matching the former `Frustum` implementation bit-for-bit.
    fn ref_eval4(
        planes: [glam::Vec4; 4],
        min: Vec3,
        max: Vec3,
        positive_for_ge: bool,
    ) -> glam::Vec4 {
        let t = Mat4::from_cols(planes[0], planes[1], planes[2], planes[3]).transpose();
        let (nx, ny, nz, w) = (t.x_axis, t.y_axis, t.z_axis, t.w_axis);
        let (hi_x, lo_x) = if positive_for_ge {
            (glam::Vec4::splat(max.x), glam::Vec4::splat(min.x))
        } else {
            (glam::Vec4::splat(min.x), glam::Vec4::splat(max.x))
        };
        let (hi_y, lo_y) = if positive_for_ge {
            (glam::Vec4::splat(max.y), glam::Vec4::splat(min.y))
        } else {
            (glam::Vec4::splat(min.y), glam::Vec4::splat(max.y))
        };
        let (hi_z, lo_z) = if positive_for_ge {
            (glam::Vec4::splat(max.z), glam::Vec4::splat(min.z))
        } else {
            (glam::Vec4::splat(min.z), glam::Vec4::splat(max.z))
        };
        let vx = glam::Vec4::select(nx.cmpge(glam::Vec4::ZERO), hi_x, lo_x);
        let vy = glam::Vec4::select(ny.cmpge(glam::Vec4::ZERO), hi_y, lo_y);
        let vz = glam::Vec4::select(nz.cmpge(glam::Vec4::ZERO), hi_z, lo_z);
        (((nx * vx) + (ny * vy)) + (nz * vz)) + w
    }

    fn ref_eval4_point(planes: [glam::Vec4; 4], point: Vec3) -> glam::Vec4 {
        let t = Mat4::from_cols(planes[0], planes[1], planes[2], planes[3]).transpose();
        let (nx, ny, nz, w) = (t.x_axis, t.y_axis, t.z_axis, t.w_axis);
        (((nx * glam::Vec4::splat(point.x)) + (ny * glam::Vec4::splat(point.y)))
            + (nz * glam::Vec4::splat(point.z)))
            + w
    }

    fn ref_intersects(f: &Frustum, min: Vec3, max: Vec3) -> bool {
        let p = &f.planes;
        let d03 = ref_eval4([p[0], p[1], p[2], p[3]], min, max, true);
        if d03.cmplt(glam::Vec4::ZERO).any() {
            return false;
        }
        let d45 = ref_eval4([p[4], p[5], p[4], p[5]], min, max, true);
        !d45.cmplt(glam::Vec4::ZERO).any()
    }

    fn ref_intersects_sphere(f: &Frustum, center: Vec3, radius: f32) -> bool {
        if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
            return true;
        }
        let p = &f.planes;
        let limit = glam::Vec4::splat(-radius);
        let d03 = ref_eval4_point([p[0], p[1], p[2], p[3]], center);
        if d03.cmplt(limit).any() {
            return false;
        }
        let d45 = ref_eval4_point([p[4], p[5], p[4], p[5]], center);
        !d45.cmplt(limit).any()
    }

    fn ref_intersects_depth(f: &Frustum, min: Vec3, max: Vec3) -> bool {
        if !min.is_finite() || !max.is_finite() || !min.cmple(max).all() {
            return true;
        }
        let p = &f.planes;
        let d45 = ref_eval4([p[4], p[5], p[4], p[5]], min, max, true);
        !d45.cmplt(glam::Vec4::ZERO).any()
    }

    fn ref_contains(f: &Frustum, min: Vec3, max: Vec3) -> bool {
        let p = &f.planes;
        let d03 = ref_eval4([p[0], p[1], p[2], p[3]], min, max, false);
        if !d03.cmpge(glam::Vec4::ZERO).all() {
            return false;
        }
        let d45 = ref_eval4([p[4], p[5], p[4], p[5]], min, max, false);
        d45.cmpge(glam::Vec4::ZERO).all()
    }

    fn ref_contains_point(f: &Frustum, point: Vec3) -> bool {
        if !point.is_finite() {
            return true;
        }
        let p = &f.planes;
        let d03 = ref_eval4_point([p[0], p[1], p[2], p[3]], point);
        if !d03.cmpge(glam::Vec4::ZERO).all() {
            return false;
        }
        let d45 = ref_eval4_point([p[4], p[5], p[4], p[5]], point);
        d45.cmpge(glam::Vec4::ZERO).all()
    }

    #[test]
    fn scalar_queries_match_four_lane_verdicts_bit_for_bit() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (((seed >> 11) as f64) / ((1u64 << 53) as f64) * 2.0 - 1.0) as f32
        };
        let pose = Mat4::from_rotation_x(-0.35) * Mat4::from_rotation_y(0.7);
        let mut nan_plane = looking_down_minus_z();
        nan_plane.planes[2] = glam::Vec4::new(f32::NAN, -0.0, 1.0, 0.0);
        nan_plane.planes[4] = glam::Vec4::new(0.0, 0.0, -1.0, f32::NAN);
        let frusta = [
            looking_down_minus_z(),
            Frustum::from_view_projection(world_projection(FOV, ASPECT, FAR) * pose),
            Frustum::from_view_projection(Mat4::orthographic_rh(-8.0, 8.0, -4.5, 4.5, 100.0, 0.05)),
            Frustum::boxed(Vec3::new(-8.0, -4.0, -16.0), Vec3::new(8.0, 4.0, 16.0)),
            nan_plane,
        ];
        let (tan_x, tan_y) = tangents();
        let special = [
            0.0_f32,
            -0.0_f32,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -0.05,
            -FAR,
            10.0 * tan_x,
            -10.0 * tan_y,
        ];
        for (fi, f) in frusta.iter().enumerate() {
            for i in 0..512_usize {
                let c = Vec3::new(next() * 120.0, next() * 64.0, next() * 600.0);
                let half = Vec3::new(next().abs() * 8.0, next().abs() * 8.0, next().abs() * 8.0);
                let (min, max) = (c - half, c + half);
                assert_eq!(
                    f.intersects(min, max),
                    ref_intersects(f, min, max),
                    "frustum {fi} box {i} intersects"
                );
                assert_eq!(
                    f.intersects_depth(min, max),
                    ref_intersects_depth(f, min, max),
                    "frustum {fi} box {i} intersects_depth"
                );
                assert_eq!(
                    f.contains(min, max),
                    ref_contains(f, min, max),
                    "frustum {fi} box {i} contains"
                );
                let radius = if i.is_multiple_of(16) {
                    -next().abs()
                } else {
                    next().abs() * 12.0
                };
                assert_eq!(
                    f.intersects_sphere(c, radius),
                    ref_intersects_sphere(f, c, radius),
                    "frustum {fi} sphere {i}"
                );
                assert_eq!(
                    f.contains_point(c),
                    ref_contains_point(f, c),
                    "frustum {fi} point {i}"
                );
            }
            for &x in &special {
                for &z in &special {
                    let p = Vec3::new(x, -0.0, z);
                    assert_eq!(f.contains_point(p), ref_contains_point(f, p));
                    assert_eq!(f.intersects(p, p), ref_intersects(f, p, p));
                    assert_eq!(f.intersects_depth(p, p), ref_intersects_depth(f, p, p));
                    assert_eq!(f.contains(p, p), ref_contains(f, p, p));
                    for &r in &[0.0_f32, -0.0, -1.0, 0.5, f32::INFINITY, f32::NAN] {
                        assert_eq!(f.intersects_sphere(p, r), ref_intersects_sphere(f, p, r));
                    }
                }
            }
        }
    }
}
