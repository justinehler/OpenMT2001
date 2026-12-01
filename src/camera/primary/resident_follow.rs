use super::{AngularTrig, Primary, Result};
use crate::{gameplay_values::camera as camera_values, x87::Sum};

/// Live operands of 0x4819c0 / 0x481a90, supplied from one resident read.
#[derive(Clone, Copy, Debug)]
pub struct ResidentFollow {
    pub position: [f32; 3],
    pub heading: f32,
    pub local_xz: [f32; 2],
    pub category_xz: [f32; 2],
}
impl Primary {
    /// 0x481990 / 0x481a50. The binding itself belongs to the process Owner.
    pub fn initialize_resident(&mut self, first_person: bool) -> Result<()> {
        self.raw[..4].copy_from_slice(&(if first_person { 10_u32 } else { 9 }).to_le_bytes());
        self.raw[0x70..0x73].copy_from_slice(if first_person { &[0, 0, 0] } else { &[1, 1, 0] });
        if !first_person {
            self.store(
                0x38,
                Sum::from_f32(camera_values::RESIDENT_FOLLOW_INIT_HEIGHT)?,
            )?;
            self.raw[0x74..0x78]
                .copy_from_slice(&camera_values::RESIDENT_FOLLOW_SMOOTHING_TICKS.to_le_bytes());
        }
        for (axis, value) in [0_f32, 1., 0.].into_iter().enumerate() {
            self.store(0x64 + axis * 4, Sum::from_f32(value)?)?;
        }
        self.store(0x78, Sum::default())?;
        self.validate()
    }
    pub fn resident_follow(
        &mut self,
        input: ResidentFollow,
        trig: &mut impl AngularTrig,
    ) -> Result<()> {
        let mut next = self.clone();
        let (eye, target) = match next.word(0) {
            10 => {
                let mut height = Sum::from_f32(input.position[1])?;
                height.add_f32(camera_values::RESIDENT_FIRST_PERSON_EYE_OFFSET_Y)?;
                let eye = [input.position[0], height.to_f32(), input.position[2]];
                let mut angle = Sum::from_f32(input.heading)?;
                angle.mul_f32(f32::from_bits(0x3c8efa35))?;
                let angle = angle.negated();
                let mut x = trig.sine(angle)?;
                x.mul_f32(camera_values::RESIDENT_FIRST_PERSON_LOOK_DISTANCE)?;
                let mut target_x = Sum::from_f32(input.position[0])?;
                target_x.add(x.negated());
                let mut z = trig.cosine(angle)?;
                z.mul_f32(camera_values::RESIDENT_FIRST_PERSON_LOOK_DISTANCE)?;
                let mut target_z = Sum::from_f32(input.position[2])?;
                target_z.add(z.negated());
                (eye, [target_x.to_f32(), eye[1], target_z.to_f32()])
            }
            9 => {
                // 0x481a90 uses the resident's local X/Z and category center,
                // not an orbit behind the rendered actor.
                let [x, z] = input.local_xz;
                if ![x, z]
                    .into_iter()
                    .chain(input.category_xz)
                    .all(f32::is_finite)
                {
                    return Err("nonfinite resident follow coordinates");
                }
                let mut length = Sum::from_f32(x)?;
                length.mul_f32(x)?;
                let target_y = camera_values::RESIDENT_THIRD_PERSON_TARGET_Y;
                length.add_f32(target_y * target_y)?;
                let mut square_z = Sum::from_f32(z)?;
                square_z.mul_f32(z)?;
                length.add(square_z);
                let length = length.sqrt()?;
                let mut target = [x, target_y, z];
                let min_radius = camera_values::RESIDENT_THIRD_PERSON_MIN_RADIUS;
                if length.compare(Sum::from_f32(min_radius)?) == std::cmp::Ordering::Less {
                    // 0x4e2b20 retains the reciprocal, stores each normalized
                    // component to f32, then 0x481b23 scales those stores by min_radius.
                    let mut reciprocal = Sum::from_i32(1);
                    reciprocal.div(length)?;
                    for value in &mut target {
                        let mut normalized = reciprocal;
                        normalized.mul_f32(*value)?;
                        let mut scaled = Sum::from_f32(normalized.to_f32())?;
                        scaled.mul_f32(min_radius)?;
                        *value = scaled.to_f32();
                    }
                }
                for (axis, center) in [(0, input.category_xz[0]), (2, input.category_xz[1])] {
                    let mut value = Sum::from_f32(target[axis])?;
                    value.add_f32(center)?;
                    target[axis] = value.to_f32();
                }
                let mut eye = target;
                for (axis, local) in [(0, x), (2, z)] {
                    let mut value = Sum::from_f32(local)?;
                    value.mul_f32(0.5)?;
                    value.add_f32(target[axis])?;
                    eye[axis] = value.to_f32();
                }
                let mut height = Sum::from_f32(target[1])?;
                height.add_f32(camera_values::RESIDENT_THIRD_PERSON_EYE_OFFSET_Y)?;
                eye[1] = height.to_f32();
                next.store(
                    0x78,
                    Sum::from_f32(camera_values::RESIDENT_THIRD_PERSON_THRESHOLD)?,
                )?;
                (eye, target)
            }
            _ => return Err("resident follow requires camera9/10"),
        };
        for (at, vector) in [(0x34, eye), (0x40, target)] {
            for (axis, value) in vector.into_iter().enumerate() {
                next.store(at + axis * 4, Sum::from_f32(value)?)?;
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn citizen_camera_kind_and_first_person_follow_live_heading() {
        let mut raw = [0; 196];
        raw[..4].copy_from_slice(&6_u32.to_le_bytes());
        let mut camera = Primary::decode(raw).unwrap();
        let mut input = ResidentFollow {
            position: [10., 2., 20.],
            heading: 0.,
            local_xz: [40., 0.],
            category_xz: [100., 200.],
        };
        camera.initialize_resident(false).unwrap();
        assert_eq!(camera.view().mode, 9);
        assert_eq!(camera.view().desired[0][1], 7.);
        assert_eq!(camera.view().current[0][1], 0.);
        camera
            .resident_follow(input, &mut crate::x87::portable_trig::PortableTrig)
            .unwrap();
        assert_eq!(camera.view().desired, [[160., 37., 200.], [140., 2., 200.]]);
        camera.initialize_resident(true).unwrap();
        assert_eq!(camera.view().mode, 10);
        camera
            .resident_follow(input, &mut crate::x87::portable_trig::PortableTrig)
            .unwrap();
        camera.common().unwrap();
        assert_eq!(
            camera.sample(0.5).unwrap(),
            [[10., 5., 20.], [10., 5., -80.]]
        );
        input.position = [15., 4., 30.];
        input.heading = 90.;
        camera
            .resident_follow(input, &mut crate::x87::portable_trig::PortableTrig)
            .unwrap();
        camera.common().unwrap();
        let [eye, target] = camera.sample(0.).unwrap();
        assert_eq!(eye, [15., 7., 30.]);
        assert!((target[0] - 115.).abs() < 0.001);
        assert!((target[2] - 30.).abs() < 0.001);
    }
}
