//! Stock Aeronautics parts rendered in a moving Sable plot.

use super::{Game, aeronautics::Part, speed_from_nbt};
use glam::{DQuat, DVec3, Mat4, Quat, Vec3};
use horizon_client::{mesher::Vertex, world::AeronauticsPartPose};
use horizon_world::nbt::Tag;
use std::{cell::RefCell, collections::HashMap};

#[derive(Default)]
pub(in crate::game) struct PlotParts(RefCell<HashMap<(u128, [i32; 3]), AnimatedPart>>);

impl PlotParts {
    pub(in crate::game) fn bearing_pose(
        &self,
        ship: u128,
        controller: [i32; 3],
    ) -> Option<AeronauticsPartPose> {
        match self.0.borrow().get(&(ship, controller))?.pose {
            pose @ Some(AeronauticsPartPose::Bearing { .. }) => pose,
            _ => None,
        }
    }
}

#[derive(Default)]
struct AnimatedPart {
    part: Option<Part>,
    sample: Option<AeronauticsPartPose>,
    pose: Option<AeronauticsPartPose>,
    small_propeller: Option<SmallPropeller>,
    seen: bool,
}

struct SmallPropeller {
    angle: f64,
    rate: f64,
    target: f64,
    tick: i64,
}

impl SmallPropeller {
    fn advance(&mut self, tick: i64) {
        let elapsed = tick.saturating_sub(self.tick).max(0) as f64;
        self.tick = tick;
        // Sum the eased rates over missed ticks so the phase is frame-rate independent.
        let remaining = 0.85_f64.powf(elapsed);
        let change = self.rate - self.target;
        self.angle =
            (self.angle + self.target * elapsed + change * 0.85 * (1.0 - remaining) / 0.15)
                .rem_euclid(360.0);
        self.rate = self.target + change * remaining;
    }
}

impl AnimatedPart {
    fn observe(&mut self, part: Part, tag: &Tag, tick: i64, rpm: f32) {
        if self.part != Some(part) {
            *self = Self {
                part: Some(part),
                ..Self::default()
            };
        }
        self.seen = true;
        // Compare tag contents independently of when the frame was rendered.
        let sample = part.read_pose(None, tag, 0, rpm);
        if matches!(part, Part::Wooden | Part::Andesite | Part::Smart)
            && let Some(AeronauticsPartPose::Rotor {
                degrees_per_tick, ..
            }) = sample
        {
            let rate = f64::from(degrees_per_tick) * 2.0;
            let rotor = self.small_propeller.get_or_insert(SmallPropeller {
                angle: 0.0,
                rate,
                target: rate,
                tick,
            });
            rotor.advance(tick);
            rotor.target = if tag.get("Speed").is_some() {
                f64::from(rpm) * 0.6
            } else {
                rate
            };
            self.pose = Some(AeronauticsPartPose::Rotor {
                angle: rotor.angle as f32,
                degrees_per_tick: rotor.rate as f32,
                tick,
            });
            return;
        }
        if sample != self.sample {
            self.pose = part.read_pose(self.pose, tag, tick, rpm);
            self.sample = sample;
        }
    }
}

impl Game<'_> {
    pub(in crate::game) fn plot_aeronautics_geometry(
        &self,
        camera: DVec3,
        alpha: f64,
        out: &mut Vec<Vertex>,
    ) {
        let Some(remote) = &self.remote else { return };
        let mut tracked = remote.plot_aeronautics.0.borrow_mut();
        let registry = self.pack.assets.registry;
        let tick = self.world.game_time;
        let time = tick as f64 + alpha;
        let range_sq = (f64::from(self.settings.render_distance) * 16.0).powi(2);
        for (id, level) in remote.sublevels.tracked_levels() {
            let ship = level.render_pose(alpha);
            for (pos @ [x, y, z], _, tag) in level.block_entities() {
                let Some(state) = registry.state(level.block(x, y, z)) else {
                    continue;
                };
                let Some(part) = Part::for_block(&state.name) else {
                    continue;
                };
                // The gyroscopic bearing and addon propeller have separate renderers.
                if matches!(
                    state.name.as_str(),
                    "aeronautics:gyroscopic_propeller_bearing" | "droneworks:drone_propeller"
                ) {
                    continue;
                }
                let rpm = speed_from_nbt(tag)
                    .filter(|rpm| rpm.is_finite())
                    .unwrap_or_default();
                let state_pose = tracked.entry((id, pos)).or_default();
                state_pose.observe(part, tag, tick, rpm);
                let corner = DVec3::from_array(pos.map(f64::from));
                if (ship.to_world(corner + 0.5) - camera).length_squared() > range_sq {
                    continue;
                }
                let world = ship.model_matrix(corner, camera).as_mat4();
                let light = horizon_client::block_entity_render::vertex_light(level.light(x, y, z));
                let parts = part.parts(
                    |key| state.properties.get(key).map(String::as_str),
                    rpm,
                    state_pose.pose,
                    time,
                    pos,
                );
                let hinge = (part == Part::Smart).then(|| {
                    smart_hinge(
                        ship.orientation(),
                        state.properties.get("axis").is_some_and(|axis| axis == "x"),
                        state
                            .properties
                            .get("ceiling")
                            .is_some_and(|ceiling| ceiling == "true"),
                    )
                });
                let parts = parts.into_iter().map(|mut piece| {
                    if let Some(hinge) = hinge
                        && piece
                            .model
                            .starts_with("aeronautics:block/smart_propeller/")
                    {
                        piece.local = hinge * piece.local;
                    }
                    piece
                });
                let _ = self.emit_create_parts_in(world, light, parts, out);
            }
        }
        tracked.retain(|_, part| std::mem::take(&mut part.seen));
    }
}

fn smart_hinge(ship: DQuat, x_axis: bool, ceiling: bool) -> Mat4 {
    let plot_forward = if x_axis { DVec3::X } else { DVec3::NEG_Z };
    let lean = (ship * plot_forward).y.atan2((ship * DVec3::Y).y);
    let sign = if x_axis == ceiling { -1.0 } else { 1.0 };
    let angle = (sign * lean).clamp(-std::f64::consts::FRAC_PI_4, std::f64::consts::FRAC_PI_4);
    let hinge_axis = if x_axis { Vec3::NEG_Z } else { Vec3::X };
    let pivot = Vec3::splat(0.5);
    Mat4::from_translation(pivot)
        * Mat4::from_quat(Quat::from_axis_angle(hinge_axis, angle as f32))
        * Mat4::from_translation(-pivot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::kinetics::aeronautics::angle_at;
    use horizon_client::sublevel::SubLevelPose;

    #[test]
    fn mounted_propeller_preserves_phase_across_movement_repeated_tags_and_stop() {
        let start = Tag::compound([("RotationSpeed", Tag::Float(6.0_f32.to_bits()))]);
        let stop = Tag::compound([("RotationSpeed", Tag::Float(0))]);
        let part = Part::Wooden;
        let mut tracked = AnimatedPart::default();
        tracked.observe(part, &start, 100, 40.0);
        let rest = part.parts(|_| Some("up"), 40.0, tracked.pose, 100.0, [0; 3]);
        tracked.observe(part, &start, 104, 40.0);
        assert!((angle_at(tracked.pose, 104.0) - 48.0).abs() < 0.001);
        let spun = part.parts(|_| Some("up"), 40.0, tracked.pose, 104.0, [0; 3]);
        let sample = Vec3::new(0.95, 0.5, 0.5);
        fn blade(
            parts: impl IntoIterator<Item = super::super::machines::MachinePart>,
            sample: Vec3,
        ) -> Vec3 {
            parts
                .into_iter()
                .find(|part| part.model.ends_with("/propeller"))
                .unwrap()
                .local
                .transform_point3(sample)
        }
        let first = blade(rest, sample);
        let turned = blade(spun, sample);
        assert!(turned.distance(first) > 0.15);
        let ship = SubLevelPose {
            position: [10.0, 3.0, -4.0],
            rotation: Quat::from_rotation_y(0.7).to_array(),
            ..SubLevelPose::default()
        };
        let corner = DVec3::new(32.0, 10.0, 48.0);
        let camera = ship.to_world(corner);
        let transformed = ship
            .model_matrix(corner, camera)
            .as_mat4()
            .transform_point3(turned);
        assert!(
            transformed.distance((ship.to_world(corner + turned.as_dvec3()) - camera).as_vec3())
                < 0.001
        );
        tracked.observe(part, &stop, 104, 0.0);
        tracked.observe(part, &stop, 200, 0.0);
        assert!((angle_at(tracked.pose, 200.0) - 116.0).abs() < 0.001);
    }

    #[test]
    fn stock_plot_propeller_responds_to_shaft_changes_before_rotation_speed_is_synced() {
        fn tag(rpm: f32, persisted_rate: f32) -> Tag {
            Tag::compound([
                ("Speed", Tag::Float(rpm.to_bits())),
                ("RotationSpeed", Tag::Float(persisted_rate.to_bits())),
            ])
        }
        let mut part = AnimatedPart::default();
        let start = tag(16.0, 0.0);
        part.observe(Part::Wooden, &start, 0, 16.0);
        part.observe(Part::Wooden, &start, 1, 16.0);
        assert!((angle_at(part.pose, 1.0) - 1.44).abs() < 0.001);
        part.observe(Part::Wooden, &start, 90, 16.0);
        let before_stop = part.small_propeller.as_ref().unwrap();
        assert!((before_stop.rate - 9.6).abs() < 0.001);
        let stop = tag(0.0, 4.8);
        part.observe(Part::Wooden, &stop, 90, 0.0);
        part.observe(Part::Wooden, &stop, 91, 0.0);
        assert!((part.small_propeller.as_ref().unwrap().rate - 8.16).abs() < 0.001);
        part.observe(Part::Wooden, &stop, 200, 0.0);
        assert!(part.small_propeller.unwrap().rate.abs() < 0.001);
    }

    #[test]
    fn mounted_bearing_plate_and_sails_share_the_correct_ship_phase() {
        let tag = Tag::compound([
            ("Angle", Tag::Float(30.0_f32.to_bits())),
            ("Running", Tag::Byte(1)),
            ("RotationSpeed", Tag::Float(2.0_f32.to_bits())),
        ]);
        let parts = PlotParts::default();
        let pos = [16, 3, 16];
        let mut tracked = parts.0.borrow_mut();
        let bearing = tracked.entry((7, pos)).or_default();
        bearing.observe(Part::Bearing, &tag, 120, 16.0);
        bearing.observe(Part::Bearing, &tag, 125, 16.0);
        drop(tracked);
        let pose = parts.bearing_pose(7, pos);
        assert!((angle_at(pose, 125.0) - 40.0).abs() < 0.001);
        assert!(parts.bearing_pose(8, pos).is_none());
    }

    #[test]
    fn smart_propeller_hinge_levels_with_the_ship_and_stops_at_45_degrees() {
        let pivot = Vec3::splat(0.5);
        for (x_axis, rotation_axis) in [(true, DVec3::Z), (false, DVec3::X)] {
            let ship = DQuat::from_axis_angle(rotation_axis, 0.3);
            let hinge = smart_hinge(ship, x_axis, false);
            assert!(hinge.transform_point3(pivot).distance(pivot) < 0.001);
            assert!(
                (ship * hinge.transform_vector3(Vec3::Y).as_dvec3()).distance(DVec3::Y) < 0.001
            );
            assert!(
                (ship
                    * smart_hinge(ship, x_axis, true)
                        .transform_vector3(Vec3::NEG_Y)
                        .as_dvec3())
                .distance(DVec3::NEG_Y)
                    > 0.1
            );
            let beyond = DQuat::from_axis_angle(rotation_axis, 1.1);
            let limited = smart_hinge(beyond, x_axis, false).transform_vector3(Vec3::Y);
            assert!((limited.y - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.001);
        }
    }
}
