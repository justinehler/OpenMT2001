//! Script operations on the existing raw camera bank. Paths are separate native
//! process globals (551dc8/551df8), not a second evolving camera record.
use super::bank::Bank;
use crate::executable::schema::{FileOffset, SourceSpan};
use sha2::{Digest, Sha256};

const PROPERTIES: [Property; 9] = [
    Property::X,
    Property::Y,
    Property::Z,
    Property::LookX,
    Property::LookY,
    Property::LookZ,
    Property::InertiaValue,
    Property::PositionInertia,
    Property::TargetInertia,
];
use crate::x87::Sum;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    X,
    Y,
    Z,
    LookX,
    LookY,
    LookZ,
    InertiaValue,
    PositionInertia,
    TargetInertia,
}
impl Property {
    pub fn named(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"x" => Self::X,
            b"y" => Self::Y,
            b"z" => Self::Z,
            b"lx" => Self::LookX,
            b"ly" => Self::LookY,
            b"lz" => Self::LookZ,
            b"inertiavalue" => Self::InertiaValue,
            b"posinertia" => Self::PositionInertia,
            b"targinertia" => Self::TargetInertia,
            _ => return None,
        })
    }
    fn offset(self) -> usize {
        match self {
            Self::X => 0x34,
            Self::Y => 0x38,
            Self::Z => 0x3c,
            Self::LookX => 0x40,
            Self::LookY => 0x44,
            Self::LookZ => 0x48,
            Self::InertiaValue => 0x74,
            Self::PositionInertia => 0x70,
            Self::TargetInertia => 0x71,
        }
    }
    pub fn encode(self, value: f64) -> u32 {
        match self {
            Self::InertiaValue => crate::economy::ftol_low_word(value) as u32,
            Self::PositionInertia | Self::TargetInertia => {
                u32::from(!value.is_nan() && value != 0.)
            }
            _ => (value as f32).to_bits(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Move startup/headless script storage into the presentation owner.
    Adopt(Box<State>),
    Mode {
        mode: u32,
        target: u32,
    },
    View(u32),
    /// Live selection admitted on the script thread before its ordered UI call.
    Building(SelectedBuilding),
    SetPositionPath([u32; 12]),
    SetLookatPath([u32; 12]),
    CalculatePosition(u32),
    CalculateLookat(u32),
    Get(Property),
    Set(Property, u32),
    ActorPosition {
        actor: i32,
        component: usize,
    },
}
pub type Handler = dyn FnMut(Request) -> Result<Option<f64>, String> + Send;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paths {
    position: [u32; 12],
    lookat: [u32; 12],
}
impl Paths {
    /// The two initial curves are executable data. Read the supplied image;
    /// do not ship original path data or assume loader-zero globals. They sit
    /// at a different place in each known build, so those are read by file
    /// offset; any other image is read at the 1.4 addresses. An image that
    /// cannot supply them keeps empty curves and says so once, instead of
    /// preventing the city from starting.
    pub fn from_image(image: &crate::pe::PeImage<'_>) -> Result<Self, String> {
        match Self::read(image) {
            Ok(paths) => Ok(paths),
            Err(error) => {
                crate::content_notice::once(
                    crate::content_notice::Feature::CameraPaths,
                    &format!("Initial camera paths are unavailable: {error}"),
                );
                Ok(Self::default())
            }
        }
    }

    fn read(image: &crate::pe::PeImage<'_>) -> Result<Self, String> {
        // Whole-file hash and file offset of the position curve; the look-at
        // curve follows it at the same distance in every known build.
        const KNOWN: [(&str, usize); 3] = [
            (
                "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
                0x1419b0,
            ),
            (
                "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
                0x1428a8,
            ),
            (
                "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
                0x14fbe8,
            ),
        ];
        let raw = image.raw();
        let hash = format!("{:x}", Sha256::digest(raw.file_bytes()));
        let known = KNOWN.iter().find(|(known, _)| *known == hash);
        let read = |index: usize| -> Result<[u32; 12], String> {
            let bytes = match known {
                Some((_, offset)) => raw.file_at(SourceSpan {
                    offset: FileOffset(offset + index * 48),
                    len: 48,
                })?,
                None => image.at(0x551dc8 + index as u32 * 48, 48)?,
            };
            let mut path = [0; 12];
            for (word, bytes) in path.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *word = u32::from_le_bytes(*bytes);
            }
            Ok(path)
        };
        Ok(Self {
            position: read(0)?,
            lookat: read(1)?,
        })
    }

    /// All writes go to the bank's requested vectors, just as 4d9ea0/4d9ef0
    /// and the registered float pointers do. No sample or inertia tick runs.
    pub fn apply(&mut self, bank: &mut Bank, request: Request) -> Result<Option<f64>, String> {
        match request {
            Request::Adopt(state) => {
                for (index, property) in PROPERTIES.into_iter().enumerate() {
                    if state.written & (1 << index) != 0 {
                        self.apply(bank, Request::Set(property, state.values[index]))?;
                    }
                }
                *self = state.paths;
            }
            Request::SetPositionPath(path) => self.position = path,
            Request::SetLookatPath(path) => self.lookat = path,
            Request::CalculatePosition(t) | Request::CalculateLookat(t) => {
                let position = matches!(request, Request::CalculatePosition(_));
                let path = if position {
                    &self.position
                } else {
                    &self.lookat
                };
                let values = cubic(path, f32::from_bits(t))?;
                bank.try_update_primary(|raw| {
                    let offset = if position { 0x34 } else { 0x40 };
                    for (axis, value) in values.into_iter().enumerate() {
                        raw[offset + axis * 4..offset + axis * 4 + 4]
                            .copy_from_slice(&value.to_bits().to_le_bytes());
                    }
                    Ok::<_, String>(())
                })?;
            }
            Request::Get(property) => {
                let at = property.offset();
                let raw = bank.primary();
                return Ok(Some(match property {
                    Property::PositionInertia | Property::TargetInertia => f64::from(raw[at]),
                    Property::InertiaValue => f64::from(i32::from_le_bytes(
                        raw[at..at + 4]
                            .try_into()
                            .map_err(|_| "camera integer width")?,
                    )),
                    _ => f64::from(f32::from_le_bytes(
                        raw[at..at + 4]
                            .try_into()
                            .map_err(|_| "camera float width")?,
                    )),
                }));
            }
            Request::Set(property, word) => bank.try_update_primary(|raw| {
                let at = property.offset();
                if matches!(
                    property,
                    Property::PositionInertia | Property::TargetInertia
                ) {
                    raw[at] = u8::from(word != 0);
                } else {
                    raw[at..at + 4].copy_from_slice(&word.to_le_bytes());
                }
                Ok::<_, String>(())
            })?,
            Request::Mode { .. } | Request::View(_) | Request::Building(_) => {
                return Err("camera mode/view requires its UI owner".into());
            }
            Request::ActorPosition { .. } => {
                // 4d9fa0 returns three without pushing outside mode 2. The Lua
                // adapter preserves its argument suffix where that is defined.
                return Ok(None);
            }
        }
        Ok(None)
    }
}

/// Script storage before a presentation owner exists (including headless).
/// Adoption consumes it: subsequent calls use the owner's Bank and Paths only.
/// The mask transports actual script writes without replacing unrelated live
/// startup/save fields with a reconstructed camera record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    values: [u32; 9],
    written: u16,
    paths: Paths,
}
impl Default for State {
    fn default() -> Self {
        // Normal level entry follows 4b9d40's world-reset setters. Derive its
        // script-visible numeric defaults without inventing a second live bank.
        let mut bank = Bank::loader_zero_storage();
        let mut dirty = 0;
        bank.set_target_words([0, 6f32.to_bits(), (-10f32).to_bits()]);
        bank.set_world_reset_final_fields(&mut dirty);
        Self::from_bank(&bank, Paths::default())
    }
}
impl State {
    pub fn has_writes(&self) -> bool {
        self.written != 0
    }
    pub fn from_bank(bank: &Bank, paths: Paths) -> Self {
        Self {
            values: PROPERTIES.map(|property| {
                let at = property.offset();
                if matches!(
                    property,
                    Property::PositionInertia | Property::TargetInertia
                ) {
                    u32::from(bank.primary()[at])
                } else {
                    let mut bytes = [0; 4];
                    bytes.copy_from_slice(&bank.primary()[at..at + 4]);
                    u32::from_le_bytes(bytes)
                }
            }),
            written: 0,
            paths,
        }
    }
    /// Saved records replace numeric values, not the process-global curves.
    pub fn restore_values(&mut self, capture: super::bank::Capture) {
        self.values = Self::from_bank(&Bank::from_capture(capture), Paths::default()).values;
        self.written = 0;
    }
    /// Overlay only headless script writes on the caller's complete raw records.
    /// Curves are process globals (551dc8/551df8), absent from native saves.
    pub fn merge_capture(&self, capture: super::bank::Capture) -> super::bank::Capture {
        let mut records = capture.into_records();
        for (index, property) in PROPERTIES.into_iter().enumerate() {
            if self.written & (1 << index) == 0 {
                continue;
            }
            let at = property.offset();
            if matches!(
                property,
                Property::PositionInertia | Property::TargetInertia
            ) {
                records[0][at] = u8::from(self.values[index] != 0);
            } else {
                records[0][at..at + 4].copy_from_slice(&self.values[index].to_le_bytes());
            }
        }
        super::bank::Capture::from_records(records)
    }
    pub fn load_paths(&mut self, image: &crate::pe::PeImage<'_>) -> Result<(), String> {
        self.paths = Paths::from_image(image)?;
        Ok(())
    }
    pub fn into_request(self) -> Request {
        Request::Adopt(Box::new(self))
    }
    pub fn apply(&mut self, request: Request) -> Result<Option<f64>, String> {
        let mut bank = Bank::loader_zero_storage();
        for (property, value) in PROPERTIES.into_iter().zip(self.values) {
            self.paths.apply(&mut bank, Request::Set(property, value))?;
        }
        let changed = match request {
            Request::Set(property, _) => PROPERTIES
                .iter()
                .position(|p| *p == property)
                .map(|i| 1 << i)
                .unwrap_or(0),
            Request::CalculatePosition(_) => 0b000_000_111,
            Request::CalculateLookat(_) => 0b000_111_000,
            _ => 0,
        };
        let result = self.paths.apply(&mut bank, request)?;
        self.values = Self::from_bank(&bank, Paths::default()).values;
        self.written |= changed;
        Ok(result)
    }
}

/// 4e2900: extended arithmetic with the original three binary32 spills;
/// parameters outside [0,1] extrapolate rather than clamp.
fn cubic(path: &[u32; 12], t: f32) -> Result<[f32; 3], String> {
    let f = |x| Sum::from_f32(x).map_err(str::to_owned);
    let mut u = f(1.)?;
    u.add(f(t)?.negated());
    let mut u2 = u;
    u2.mul(u);
    let mut t2 = f(t)?;
    t2.mul_f32(t).map_err(str::to_owned)?;
    let t2 = t2.to_f32();
    let mut u3 = u2;
    u3.mul(u);
    let u3 = u3.to_f32();
    let mut first = u2;
    first.mul_f32(t).map_err(str::to_owned)?;
    first.mul_f32(3.).map_err(str::to_owned)?;
    let first = first.to_f32();
    let mut second = u;
    second.mul_f32(t2).map_err(str::to_owned)?;
    second.mul_f32(3.).map_err(str::to_owned)?;
    let mut third = f(t2)?;
    third.mul_f32(t).map_err(str::to_owned)?;
    let mut result = [0.; 3];
    for (axis, value) in result.iter_mut().enumerate() {
        let mut total = third;
        total
            .mul_f32(f32::from_bits(path[9 + axis]))
            .map_err(str::to_owned)?;
        for (weight, point) in [(second, 6), (f(first)?, 3), (f(u3)?, 0)] {
            let mut term = weight;
            term.mul_f32(f32::from_bits(path[point + axis]))
                .map_err(str::to_owned)?;
            total.add(term);
        }
        *value = total.to_f32();
    }
    Ok(result)
}

/// A live building identity and exactly the fields read by 481cb0. Produce
/// on Host's thread BEFORE its synchronous camera request. These words are
/// not obtained from Inspection.scene, a saved snapshot or Status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedBuilding {
    pub business_slot: u32,
    pub building_slot: u32,
    pub category_id: u32,
    pub selected_xz_words: [u32; 2],
    pub building_kind: u32,
    pub entrance_words: [u32; 3],
}

/// 0x4d9d40 resolves the business and applies its selection before returning
/// to Lua. Admit against the live pools here; no UI callback reenters the VM.
pub fn selected_business(
    businesses: &[[u8; 0x220]],
    buildings: &[[u8; 0x394]],
    categories: &[[u8; 0x17c]; 52],
    target: u32,
) -> Result<SelectedBuilding, String> {
    let business = businesses
        .get(target as usize)
        .ok_or("Camera.SetMode13 business leaves current pool")?;
    if business[0x21c] == 0 {
        return Err("Camera.SetMode13 business is not live".into());
    }
    let slot = i16::from_le_bytes(business[8..10].try_into().unwrap());
    let slot = usize::try_from(slot).map_err(|_| "Camera.SetMode13 building link is negative")?;
    let building = buildings
        .get(slot)
        .ok_or("Camera.SetMode13 building leaves current pool")?;
    let word = |at| u32::from_le_bytes(building[at..at + 4].try_into().unwrap());
    if building[0x3f] == 0 || word(0x1c) != target {
        return Err("Camera.SetMode13 live reciprocal link disagrees".into());
    }
    let offset = word(0x40)
        .checked_sub(crate::building_geometry::V14_CATEGORY_BASE)
        .ok_or("Camera.SetMode13 category precedes arena")?;
    if offset % 0x17c != 0 || offset / 0x17c >= 52 {
        return Err("Camera.SetMode13 category leaves arena".into());
    }
    let category = (offset / 0x17c) as usize;
    let chains = crate::building_pool::category_chains(categories, buildings, 0x591318)?;
    if !chains[category].contains(&slot) {
        return Err("Camera.SetMode13 building is no longer linked".into());
    }
    let category_id = u32::from_le_bytes(categories[category][..4].try_into().unwrap());
    Ok(SelectedBuilding {
        business_slot: target,
        building_slot: slot as u32,
        category_id,
        selected_xz_words: [word(0x0c), word(0x10)],
        building_kind: word(0x24),
        // Native reads these raw slots when its auto/non-landscape branch
        // reaches them. Do not require count>0 or use Scene's Option entrance.
        entrance_words: std::array::from_fn(|i| word(0x224 + i * 4)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_boolean_comparison_treats_unordered_as_zero() {
        for property in [Property::PositionInertia, Property::TargetInertia] {
            // 4d6a5d tests C3: both zero and unordered store byte zero.
            for value in [0., -0., f64::NAN] {
                assert_eq!(property.encode(value), 0);
            }
            for value in [1., -0.5, f64::INFINITY] {
                assert_eq!(property.encode(value), 1);
            }
        }
    }

    #[test]
    fn headless_save_roundtrip_keeps_writes_and_opaque_bytes() {
        let records = [[0xa5; 196]; 2];
        let initial = super::super::bank::Capture::from_records(records);
        let mut state = State::default();
        state.restore_values(initial);
        state
            .apply(Request::Set(Property::X, 17.25f32.to_bits()))
            .unwrap();
        state
            .apply(Request::Set(Property::PositionInertia, 0))
            .unwrap();
        state
            .apply(Request::SetPositionPath([3f32.to_bits(); 12]))
            .unwrap();
        let saved = state.merge_capture(initial);
        let mut expected = records;
        expected[0][0x34..0x38].copy_from_slice(&17.25f32.to_le_bytes());
        expected[0][0x70] = 0;
        assert_eq!(saved.into_records(), expected);
        state
            .apply(Request::Set(Property::X, 99f32.to_bits()))
            .unwrap();
        state.restore_values(saved);
        assert_eq!(state.apply(Request::Get(Property::X)).unwrap(), Some(17.25));
        assert_eq!(
            state
                .apply(Request::Get(Property::PositionInertia))
                .unwrap(),
            Some(0.)
        );
        assert_eq!(state.merge_capture(saved), saved);
        state.apply(Request::CalculatePosition(0)).unwrap();
        assert_eq!(state.apply(Request::Get(Property::X)).unwrap(), Some(3.));
    }

    #[test]
    fn headless_restore_keeps_process_paths_and_uses_saved_properties() {
        let mut state = State::default();
        state
            .apply(Request::SetPositionPath([9f32.to_bits(); 12]))
            .unwrap();
        let mut bank = Bank::loader_zero_storage();
        Paths::default()
            .apply(&mut bank, Request::Set(Property::X, 12f32.to_bits()))
            .unwrap();
        state.restore_values(bank.capture());
        assert_eq!(state.apply(Request::Get(Property::X)).unwrap(), Some(12.));
        state.apply(Request::CalculatePosition(0)).unwrap();
        assert_eq!(state.apply(Request::Get(Property::X)).unwrap(), Some(9.));
        let mut owner = Bank::from_capture(bank.capture());
        Paths::default()
            .apply(&mut owner, state.into_request())
            .unwrap();
        assert_eq!(&owner.primary()[0x34..0x38], &9f32.to_le_bytes());
    }
}
