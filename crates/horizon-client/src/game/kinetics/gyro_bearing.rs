//! Gyroscopic Aeronautics bearings, including their plate and moving plot pose.

use super::{
    Game, aeronautics,
    machines::{MachinePart, centred, part},
    speed_from_nbt,
};
use glam::{DQuat, DVec3, Mat4, Quat, Vec3};
use horizon_client::mesher::Vertex;
use horizon_client::sable::DimensionPhysics;
use horizon_client::sublevel::SubLevel;
use horizon_client::world::AeronauticsPartPose;
use horizon_core::{position::BlockPos, random::LegacyRandom};
use horizon_world::{level::{LevelAccess, Ticks}, nbt::Tag, registry::BlockStateId};
use std::{cell::{Cell, RefCell}, collections::HashMap};

pub(in crate::game) const BLOCK: &str = "aeronautics:gyroscopic_propeller_bearing";
const PLATE: &str = "aeronautics:block/gyroscopic_propeller_bearing/metal_bearing_plate";
const HEAD: &str = "aeronautics:block/gyroscopic_propeller_bearing/piston_head";
const POLE: &str = "aeronautics:block/gyroscopic_propeller_bearing/piston_pole";

#[derive(Default)]
pub(in crate::game) struct GyroBearings {
    pub(in crate::game) dimensions: Vec<DimensionPhysics>,
    tracked: RefCell<HashMap<[i32; 3], GyroBearing>>,
}

struct GyroBearing {
    ship: u128,
    normal: Vec3,
    previous: Vec3,
    direction: Vec3,
    tick: i64,
    bearing: Option<AeronauticsPartPose>,
    powered: bool,
    rendered: Option<RenderedPlate>,
    seen: bool,
}

struct RenderedPlate {
    normal: Vec3,
    vertices: usize,
    parts: usize,
}

impl GyroBearings {
    pub(in crate::game) fn clear_plots(&mut self) {
        self.tracked.get_mut().clear();
    }

    pub(in crate::game) fn pose(
        &self,
        pos: [i32; 3],
        alpha: f64,
    ) -> Option<(Vec3, Quat, Option<AeronauticsPartPose>)> {
        self.tracked.borrow().get(&pos).map(|bearing| {
            (bearing.normal, bearing.tilt(alpha), bearing.bearing)
        })
    }

    fn gravity(&self, dimension: Option<&str>) -> DVec3 {
        self.dimensions
            .iter()
            .filter(|entry| Some(entry.dimension.as_str()) == dimension && entry.gravity.is_some())
            .max_by_key(|entry| entry.priority)
            .and_then(|entry| entry.gravity)
            .map(|gravity| DVec3::from_array(gravity.map(f64::from)))
            .unwrap_or(DVec3::new(0.0, -11.0, 0.0))
    }
}

impl GyroBearing {
    fn new(ship: u128, normal: Vec3, tick: i64) -> Self {
        Self {
            ship,
            normal,
            previous: normal,
            direction: normal,
            tick,
            bearing: None,
            powered: false,
            rendered: None,
            seen: false,
        }
    }

    fn update(&mut self, tick: i64, rotation: DQuat, gravity: DVec3, rpm: f32, powered: bool) {
        let steps = tick.saturating_sub(self.tick).clamp(0, 64);
        self.tick = tick;
        self.powered = powered;
        let target = gyroscopic_target(self.normal, rotation, gravity, rpm, powered);
        for _ in 0..steps {
            self.previous = self.direction;
            let step = (target - self.direction).clamp_length_max(0.05);
            self.direction = (self.direction + step).normalize();
        }
    }

    fn tilt(&self, alpha: f64) -> Quat {
        Quat::from_rotation_arc(self.normal, self.previous)
            .slerp(Quat::from_rotation_arc(self.normal, self.direction), alpha as f32)
    }
}

fn gyroscopic_target(normal: Vec3, rotation: DQuat, gravity: DVec3, rpm: f32, powered: bool) -> Vec3 {
    if powered || !rpm.is_finite() || rpm == 0.0 {
        return normal;
    }
    let Some(up) = (-gravity).try_normalize() else {
        return normal;
    };
    let target = (rotation.conjugate() * up).as_vec3();
    let dot = target.dot(normal).clamp(-1.0, 1.0);
    let offset = -dot + (1.01 - dot * dot).sqrt() / 12.0_f32.to_radians().tan();
    let target = (target + normal * offset.max(0.0)).normalize();
    target.lerp(normal, 1.0 - rpm.abs().min(1.0))
}

impl Game<'_> {
    pub(in crate::game) fn gyro_bearing_geometry(
        &self,
        camera: DVec3,
        alpha: f64,
        out: &mut Vec<Vertex>,
    ) {
        let Some(remote) = &self.remote else { return };
        let registry = self.pack.assets.registry;
        if registry.default_state(BLOCK).is_none() {
            return;
        }
        let state = &remote.gyro_bearings;
        let gravity = state.gravity(remote.sable_dimension.as_deref());
        let tick = self.world.game_time;
        let range = f64::from(self.settings.render_distance) * 16.0;
        let mut tracked = state.tracked.borrow_mut();
        for (id, level) in remote.sublevels.tracked_levels() {
            let pose = level.render_pose(alpha);
            for (pos @ [x, y, z], _, tag) in level.block_entities() {
                let Some(block) = registry.state(level.block(x, y, z)) else { continue };
                if block.name != BLOCK {
                    continue;
                }
                let facing = block.properties.get("facing").map_or("up", String::as_str);
                let normal = (aeronautics::up_mount(facing) * Vec3::Y).round();
                let cached = tracked.entry(pos).or_insert_with(|| GyroBearing::new(id, normal, tick));
                if cached.ship != id || cached.normal != normal {
                    *cached = GyroBearing::new(id, normal, tick);
                }
                cached.seen = true;
                let rpm = speed_from_nbt(tag).unwrap_or_default();
                let bearing = aeronautics::Part::GyroBearing.read_pose(cached.bearing, tag, tick, rpm);
                if bearing_rate(bearing) != bearing_rate(cached.bearing)
                    || cached.bearing.is_none()
                {
                    cached.bearing = bearing;
                }
                let powered = self.gyro_has_signal(level, pos, tag);
                let assembled = matches!(tag.get("Running"), Some(Tag::Byte(1)));
                cached.update(tick, level.logical_pose().orientation(), gravity, if assembled { rpm } else { 0.0 }, powered);
                cached.rendered = None;

                let origin = DVec3::from_array(pos.map(f64::from));
                if (pose.to_world(origin + 0.5) - camera).length_squared() > range * range {
                    continue;
                }
                let matrix = pose.model_matrix(origin, camera).as_mat4();
                let light = horizon_client::block_entity_render::vertex_light(level.light(x, y, z));
                let angle = aeronautics::angle_at(cached.bearing, tick as f64 + alpha);
                let tilt = cached.tilt(alpha);
                let [plate, shaft, h0, p0, h1, p1, h2, p2, h3, p3] = plate_parts(facing, tilt, angle);
                let normal = plate.local.transform_vector3(Vec3::Y).normalize();
                let start = out.len();
                if self.emit_create_parts_in(matrix, light, [plate], out).is_some() {
                    let vertices = out.len() - start;
                    let mut parts = 1;
                    for part in [shaft, h0, p0, h1, p1, h2, p2, h3, p3] {
                        parts += usize::from(self.emit_create_parts_in(matrix, light, [part], out).is_some());
                    }
                    cached.rendered = Some(RenderedPlate { normal, vertices, parts });
                }
            }
        }
        tracked.retain(|_, bearing| std::mem::take(&mut bearing.seen));
    }

    fn gyro_has_signal(&self, plot: &SubLevel, pos: [i32; 3], tag: &Tag) -> bool {
        let mut level = PlotSignals {
            plot,
            clock: self.world.game_time,
            random: LegacyRandom::new(0),
            missing: Cell::new(false),
        };
        let [x, y, z] = pos;
        self.res.behaviours().has_neighbor_signal(
            &mut level, &mut Ticks::default(), BlockPos::new(x, y, z),
        ) || (level.missing.get() && matches!(tag.get("IsPowered"), Some(Tag::Byte(value)) if *value != 0))
    }

    pub(in crate::game) fn gyro_bearing_status(&self) -> serde_json::Value {
        let Some(remote) = &self.remote else {
            return serde_json::json!([]);
        };
        let tracked = remote.gyro_bearings.tracked.borrow();
        let mut rendered: Vec<_> = tracked
            .iter()
            .filter_map(|(pos, bearing)| {
                let plate = bearing.rendered.as_ref()?;
                Some((*pos, serde_json::json!({
                    "controller": pos,
                    "normal": plate.normal.to_array(),
                    "powered": bearing.powered,
                    "vertices": plate.vertices,
                    "parts": plate.parts,
                    "model": PLATE,
                })))
            })
            .collect();
        rendered.sort_unstable_by_key(|(pos, _)| *pos);
        serde_json::Value::Array(rendered.into_iter().map(|(_, value)| value).collect())
    }
}

/// Read-only backing blocks for the existing vanilla redstone signal query.
struct PlotSignals<'a> {
    plot: &'a SubLevel,
    clock: i64,
    random: LegacyRandom,
    missing: Cell<bool>,
}

impl LevelAccess for PlotSignals<'_> {
    fn block_state(&self, pos: BlockPos) -> BlockStateId {
        if !self.is_loaded(pos) {
            self.missing.set(true);
        }
        self.plot.block(pos.x, pos.y, pos.z)
    }

    fn set_raw(&mut self, _: BlockPos, _: BlockStateId) -> Option<BlockStateId> {
        None
    }

    fn is_loaded(&self, pos: BlockPos) -> bool {
        self.plot.loaded(pos.x, pos.z)
    }

    fn random(&mut self) -> &mut LegacyRandom {
        &mut self.random
    }

    fn game_time(&self) -> i64 {
        self.clock
    }
}

fn bearing_rate(pose: Option<AeronauticsPartPose>) -> Option<f32> {
    match pose {
        Some(AeronauticsPartPose::Bearing { degrees_per_tick, .. }) => Some(degrees_per_tick),
        _ => None,
    }
}

pub(super) fn plate_parts(facing: &str, tilt: Quat, angle: f32) -> [MachinePart; 10] {
    let mount = aeronautics::up_mount(facing);
    let normal = (mount * Vec3::Y).round();
    let axis = normal.abs();
    let rotation = tilt * Quat::from_axis_angle(axis, angle.to_radians()) * mount;
    let plate_pivot = Vec3::splat(0.5) + normal * 0.25;
    let plate = Mat4::from_translation(plate_pivot)
        * Mat4::from_quat(rotation)
        * Mat4::from_translation(-Vec3::splat(0.5) - Vec3::Y * 0.25);
    let pole_axis = tilt.conjugate() * normal;
    let opposite = Quat::from_rotation_x(std::f32::consts::PI);
    std::array::from_fn(|i| match i {
        0 => part(PLATE, plate),
        1 => part("create:block/shaft_half", centred(mount * opposite)),
        _ => {
            let arm = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * ((i - 2) / 2) as f32);
            let radial = mount * (arm * (Vec3::X * (5.9 / 16.0)));
            let travel = radial.dot(pole_axis) / normal.dot(pole_axis) + 3.0 / 16.0;
            let at = Mat4::from_translation(Vec3::splat(0.5) + radial + normal * travel);
            if i % 2 == 0 {
                part(HEAD, at * Mat4::from_quat(tilt * mount * arm))
            } else {
                part(POLE, at * Mat4::from_quat(mount * arm)
                    * Mat4::from_translation(Vec3::Y * (0.5 / 16.0)))
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_gyro_caps_local_tilt_and_centres_under_redstone() {
        let hull = DQuat::from_rotation_x(20.0_f64.to_radians());
        let gravity = DVec3::new(0.0, -11.0, 0.0);
        let target = gyroscopic_target(Vec3::Y, hull, gravity, 32.0, false);
        assert!((11.0..12.1).contains(&target.angle_between(Vec3::Y).to_degrees()));
        assert!(target.z < 0.0);
        for (speed, locked, gravity) in [(32.0, true, gravity), (0.0, false, gravity), (32.0, false, DVec3::ZERO)] {
            assert_eq!(gyroscopic_target(Vec3::Y, hull, gravity, speed, locked), Vec3::Y);
        }
    }
}
