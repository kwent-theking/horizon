//! Spin of an Aeronautics propeller contraption around its spawn axis.

use super::{packet, text, valid_position};
use glam::{DVec3, Mat4, Quat, Vec3};
use horizon_client::world::AeronauticsPartPose;
use horizon_world::nbt::Tag;

pub(super) const ENTITY: &str = "aeronautics:propeller_bearing_contraption";

pub(super) struct Rotor {
    pub(super) controller: [i32; 3],
    axis: Vec3,
    spawn_angle: f32,
}

impl Rotor {
    pub(super) fn from_spawn(origin: DVec3, tag: &Tag) -> Option<Self> {
        let relative = packet::decode_pos(tag.get("ControllerRelative")?)?;
        let controller = origin.floor() + DVec3::from_array(relative.map(f64::from));
        if !valid_position(controller.to_array()) {
            return None;
        }
        let axis = match text(tag.get("Axis"))?.as_str() {
            "X" => Vec3::X,
            "Y" => Vec3::Y,
            "Z" => Vec3::Z,
            _ => return None,
        };
        let Tag::Float(bits) = tag.get("Angle")? else {
            return None;
        };
        let spawn_angle = f32::from_bits(*bits);
        spawn_angle.is_finite().then_some(Self {
            controller: controller.as_ivec3().to_array(),
            axis,
            spawn_angle,
        })
    }

    pub(super) fn transform(&self, angle: Option<f32>, tilt: Option<(Vec3, Quat)>) -> Mat4 {
        let center = Vec3::splat(0.5);
        let spin = Mat4::from_axis_angle(self.axis, angle.unwrap_or(self.spawn_angle).to_radians());
        let (lever, tilt) = tilt.map_or((Vec3::ZERO, Quat::IDENTITY), |(normal, tilt)| (normal * 0.75, tilt));
        Mat4::from_translation(center - lever)
            * Mat4::from_quat(tilt)
            * Mat4::from_translation(lever)
            * spin
            * Mat4::from_translation(-center)
    }
}

pub(super) fn controller_angle(
    pose: AeronauticsPartPose,
    now: i64,
    alpha: f64,
    stalled: bool,
) -> Option<f32> {
    let AeronauticsPartPose::Bearing {
        angle,
        degrees_per_tick,
        tick,
    } = pose
    else {
        return None;
    };
    let elapsed = if stalled {
        0.0
    } else {
        (now as f64 + alpha - tick as f64).max(0.0)
    };
    Some((f64::from(angle) + elapsed * f64::from(degrees_per_tick)).rem_euclid(360.0) as f32)
}

#[derive(serde::Serialize)]
pub(super) struct RenderedRotor {
    pub(super) controller: [i32; 3],
    pub(super) entity: i32,
    pub(super) vertices: usize,
    pub(super) point_from_anchor: [f32; 3],
    pub(super) plot_normal: Option<[f32; 3]>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::Writer;
    use horizon_world::registry::BlockStateId;
    use horizon_world::nbt;

    #[test]
    fn bearing_rotor_uses_spawn_axis_and_controller_angle() {
        let (tag, _) = nbt::parse_snbt(r#"{ControllerRelative:[I;0,0,1],Axis:"Z",Angle:-90.0f}"#)
            .unwrap();
        let rotor = Rotor::from_spawn(DVec3::new(5.0, 300.0, 6.0), &tag).unwrap();
        assert_eq!(rotor.controller, [5, 300, 7]);
        let sail = Vec3::new(1.5, 0.5, 0.5);
        assert!(rotor
            .transform(None, None)
            .transform_point3(sail)
            .abs_diff_eq(Vec3::new(0.5, -0.5, 0.5), 1e-5));
        let pose = AeronauticsPartPose::Bearing {
            angle: 0.0,
            degrees_per_tick: 5.0,
            tick: 10,
        };
        let angle = controller_angle(pose, 27, 1.0, false);
        assert!(rotor
            .transform(angle, None)
            .transform_point3(sail)
            .abs_diff_eq(Vec3::new(0.5, 1.5, 0.5), 1e-5));
        assert_eq!(controller_angle(pose, 27, 1.0, true), Some(0.0));
    }

    #[test]
    fn bearing_rotor_spawns_both_sails_and_removes_with_its_entity() {
        let snbt = r#"{ControllerRelative:[I;0,0,1],Axis:"Z",Angle:0.0f,
            Contraption:{Type:"create:bearing",Blocks:{
            Palette:[{Name:"create:white_sail",Properties:{facing:"north"}}],
            BlockList:[{Pos:0L,State:0},{Pos:274877906944L,State:0}]}}}"#;
        let (tag, _) = nbt::parse_snbt(snbt).unwrap();
        let mut wire = Writer::new();
        wire.varint(42);
        wire.byte_array(&nbt::write_network(&tag, nbt::Limits::default()).unwrap());

        let mut state = super::super::State::default();
        assert!(state.add(42, ENTITY, [5.0, 300.0, 6.0], 0.0, 0.0));
        assert!(state.apply_spawn(&wire.data, |block| {
            (block.name == "create:white_sail").then_some(BlockStateId(2))
        }));
        let pose = state.visual(42, 0.0, Default::default()).unwrap();
        assert_eq!(pose.blocks.len(), 2);
        assert_eq!(pose.blocks[1].local, [1, 0, 0]);
        state.remove(42);
        assert!(state.visual(42, 0.0, Default::default()).is_none());
    }
}
