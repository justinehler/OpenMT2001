use super::*;
use data::economy::*;
impl Value for PlacementParameters {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.origin_shift)?;
        float(out, self.grid_scale)?;
        float(out, self.midpoint_scale)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            origin_shift: input.f32()?,
            grid_scale: input.f32()?,
            midpoint_scale: input.f32()?,
        })
    }
}
impl Value for BusinessInitialization {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.rent_multiplier)?;
        float(out, self.special_rent_multiplier)?;
        double(out, self.price_bias)?;
        float(out, self.price_scale)?;
        float(out, self.price_inverse_scale)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            rent_multiplier: input.f32()?,
            special_rent_multiplier: input.f32()?,
            price_bias: input.f64()?,
            price_scale: input.f32()?,
            price_inverse_scale: input.f32()?,
        })
    }
}
impl Value for BusinessConversion {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        double(out, self.percentage_scale)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            percentage_scale: input.f64()?,
        })
    }
}
impl Value for DemolitionParameters {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.random_scale)?;
        float(out, self.velocity_center)?;
        float(out, self.drift)?;
        float(out, self.rise)?;
        float(out, self.point_size)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            random_scale: input.f32()?,
            velocity_center: input.f32()?,
            drift: input.f32()?,
            rise: input.f32()?,
            point_size: input.f32()?,
        })
    }
}

fn double(out: &mut Vec<u8>, value: f64) -> Result<()> {
    if !value.is_finite() {
        return Err(Error::Invalid("nonfinite f64"));
    }
    out.extend(value.to_bits().to_le_bytes());
    Ok(())
}
impl Value for ConstructionParameters {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        double(out, self.volume_scale)?;
        double(out, self.volume_bias)?;
        float(out, self.category_scale)?;
        float(out, self.category_bias)?;
        out.extend(3u32.to_le_bytes());
        for value in self.quality {
            float(out, value)?;
        }
        double(out, self.rent_unit)
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        let volume_scale = input.f64()?;
        let volume_bias = input.f64()?;
        let category_scale = input.f32()?;
        let category_bias = input.f32()?;
        input.rows(3)?;
        let mut quality = [0.0; 3];
        for value in &mut quality {
            *value = input.f32()?;
        }
        Ok(Self {
            volume_scale,
            volume_bias,
            category_scale,
            category_bias,
            quality,
            rent_unit: input.f64()?,
        })
    }
}
impl Value for ConstructionAllowance {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(self.amount.to_le_bytes());
        float(out, self.discount)
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            amount: i32::from_le_bytes(
                input
                    .take(4)?
                    .try_into()
                    .map_err(|_| Error::Invalid("i32"))?,
            ),
            discount: input.f32()?,
        })
    }
}
fn valid_name(bytes: &[u8]) -> bool {
    !bytes.is_empty()
        && bytes.len() <= 31
        && bytes
            .iter()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'/' | b'\\' | b':'))
}
impl Value for BuildingDefaults {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(3u32.to_le_bytes());
        for (name, row) in self.names.iter().zip(self.rows) {
            if !valid_name(name) {
                return Err(Error::Invalid("building name"));
            }
            out.push(1); // Encoding tag 1: original ASCII bytes, no terminator.
            out.extend((name.len() as u32).to_le_bytes());
            out.extend(name);
            for value in row {
                out.extend(value.to_le_bytes());
            }
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(3)?;
        let mut names = std::array::from_fn(|_| Vec::new());
        let mut rows = [[0; 3]; 3];
        for (name, row) in names.iter_mut().zip(&mut rows) {
            if input.take(1)? != [1] {
                return Err(Error::Invalid("unknown string encoding"));
            }
            let len = input.u32()? as usize;
            if !(1..=31).contains(&len) {
                return Err(Error::Invalid("building name length"));
            }
            let bytes = input.take(len)?;
            if !valid_name(bytes) {
                return Err(Error::Invalid("building name"));
            }
            *name = bytes.to_vec();
            for cell in row {
                *cell = input.u16()?;
            }
        }
        Ok(Self { names, rows })
    }
}
impl Value for BusinessDefinitions {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(45u32.to_le_bytes());
        // Fixed scalar cells, never Rust memory. Label slots are owned by
        // economy.business_labels and reconstructed as structural zeroes.
        for row in &self.rows {
            for offset in (0..116).step_by(4).filter(|at| !matches!(at, 4 | 8)) {
                let cell = u32::from_le_bytes(
                    row[offset..offset + 4]
                        .try_into()
                        .map_err(|_| Error::Invalid("business scalar cell"))?,
                );
                out.extend(cell.to_le_bytes());
            }
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(45)?;
        let mut rows = [[0; 116]; 45];
        for row in &mut rows {
            for offset in (0..116).step_by(4).filter(|at| !matches!(at, 4 | 8)) {
                row[offset..offset + 4].copy_from_slice(&input.u32()?.to_le_bytes());
            }
        }
        Ok(Self { rows })
    }
    fn validate(&self, _id: ItemId) -> Result<()> {
        for (id, row) in self.rows.iter().enumerate() {
            if row[..4] != (id as u32).to_le_bytes() || row[4..12] != [0; 8] || row[0x4c] > 6 {
                return Err(Error::Invalid(
                    "business row identity, labels or product count",
                ));
            }
        }
        Ok(())
    }
}
