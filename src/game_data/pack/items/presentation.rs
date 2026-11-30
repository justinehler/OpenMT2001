use super::*;
use data::presentation::*;

impl Value for Trees {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(9u32.to_le_bytes());
        for value in self.colors {
            out.extend(value.to_le_bytes());
        }
        for table in [self.angles, self.multipliers] {
            out.extend(8u32.to_le_bytes());
            for value in table {
                float(out, value)?;
            }
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(9)?;
        let mut colors = [0; 9];
        for value in &mut colors {
            *value = input.u32()?;
        }
        let mut tables = [[0.0; 8]; 2];
        for table in &mut tables {
            input.rows(8)?;
            for value in table {
                *value = input.f32()?;
            }
        }
        Ok(Self {
            colors,
            angles: tables[0],
            multipliers: tables[1],
        })
    }
}
impl Value for PulseLights {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(4u32.to_le_bytes());
        for row in self.rows {
            out.extend(row.counter.to_le_bytes());
            out.extend(row.period.to_le_bytes());
            out.extend(row.level.to_le_bytes());
            out.push(u8::from(row.rising));
            out.extend(row.color.to_le_bytes());
            out.extend(row.size.to_le_bytes());
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(4)?;
        let mut rows = [PulseRow {
            counter: 0,
            period: 0,
            level: 0,
            rising: false,
            color: 0,
            size: 0,
        }; 4];
        for row in &mut rows {
            row.counter = input.u32()?;
            row.period = input.u32()?;
            row.level = i32::from_le_bytes(
                input
                    .take(4)?
                    .try_into()
                    .map_err(|_| Error::Invalid("i32"))?,
            );
            row.rising = input.boolean()?;
            row.color = input.u32()?;
            row.size = input.u32()?;
        }
        Ok(Self { rows })
    }
    fn validate(&self, _id: ItemId) -> Result<()> {
        if self
            .rows
            .iter()
            .any(|r| r.period == 0 || r.level != 0 || r.color >> 24 != 0)
        {
            return Err(Error::Invalid("pulse initialization"));
        }
        Ok(())
    }
}
impl Value for LightHalos {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(16u32.to_le_bytes());
        out.extend(self.thresholds);
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(16)?;
        let mut thresholds = [0; 16];
        thresholds.copy_from_slice(input.take(16)?);
        Ok(Self { thresholds })
    }
}
impl Value for Materials {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(45u32.to_le_bytes());
        out.extend(self.available.map(u8::from));
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(45)?;
        let mut available = [false; 45];
        for cell in &mut available {
            *cell = input.boolean()?;
        }
        Ok(Self { available })
    }
    fn validate(&self, _id: ItemId) -> Result<()> {
        // The source product registers thirty groups of sixteen textures.
        if self.available.iter().filter(|v| **v).count() != 30 {
            return Err(Error::Invalid("material group count"));
        }
        Ok(())
    }
}
impl Value for Stars {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(584u32.to_le_bytes());
        for row in self.records {
            for value in row {
                float(out, value)?;
            }
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(584)?;
        let mut records = [[0.0; 4]; 584];
        for row in &mut records {
            for value in row {
                *value = input.f32()?;
            }
        }
        Ok(Self { records })
    }
    fn validate(&self, _id: ItemId) -> Result<()> {
        let norm = |r: &[f32; 4]| r[..3].iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
        let first = norm(&self.records[0]);
        if first <= f64::from(f32::MIN_POSITIVE)
            || !self
                .records
                .iter()
                .all(|r| (norm(r) / first - 1.0).abs() < 0.001)
        {
            return Err(Error::Invalid("star sphere relationship"));
        }
        Ok(())
    }
}
impl Value for AppearanceMaterials {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        for table in [
            self.sign_back,
            self.awning_trim,
            self.sign_front,
            self.banner_back,
        ] {
            out.extend(11u32.to_le_bytes());
            for id in table {
                out.extend(id.to_le_bytes());
            }
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        let mut tables = [[0; 11]; 4];
        for table in &mut tables {
            input.rows(11)?;
            for id in table {
                *id = input.u32()?;
            }
        }
        Ok(Self {
            sign_back: tables[0],
            awning_trim: tables[1],
            sign_front: tables[2],
            banner_back: tables[3],
        })
    }
    fn validate(&self, _id: ItemId) -> Result<()> {
        let ids: Vec<_> = self
            .sign_back
            .iter()
            .chain(&self.awning_trim)
            .chain(&self.sign_front)
            .chain(&self.banner_back)
            .copied()
            .collect();
        if ids.iter().any(|id| *id >= 65536) || ids.into_iter().collect::<BTreeSet<_>>().len() <= 11
        {
            return Err(Error::Invalid("appearance texture row references"));
        }
        Ok(())
    }
}
