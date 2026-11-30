use super::*;
use data::{OfferRetry, transport::*};
impl Value for OfferRetry {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.loan_cash_cutoff)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            loan_cash_cutoff: input.f32()?,
        })
    }
}
impl Value for RoadMotion {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.unbounded)?;
        float(out, self.end_offset)?;
        float(out, self.lookahead)?;
        float(out, self.entry_space)?;
        float(out, self.spacing)?;
        float(out, self.node_fraction)?;
        float(out, self.distance_scale)?;
        float(out, self.maximum_speed)?;
        float(out, self.response)?;
        float(out, self.acceleration)?;
        float(out, self.minimum_speed)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            unbounded: input.f32()?,
            end_offset: input.f32()?,
            lookahead: input.f32()?,
            entry_space: input.f32()?,
            spacing: input.f32()?,
            node_fraction: input.f32()?,
            distance_scale: input.f32()?,
            maximum_speed: input.f32()?,
            response: input.f32()?,
            acceleration: input.f32()?,
            minimum_speed: input.f32()?,
        })
    }
}
impl Value for RoadConstruction {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.lane_offset)?;
        float(out, self.lane_end)?;
        float(out, self.unit)?;
        float(out, self.node_fraction)?;
        float(out, self.connector_inner)?;
        float(out, self.connector_outer)?;
        float(out, self.ramp_end)?;
        float(out, self.ramp_lateral)?;
        float(out, self.ramp_longitudinal)?;
        float(out, self.ramp_control)?;
        float(out, self.ramp_drop)?;
        float(out, self.ramp_depth)?;
        float(out, self.gate_height)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            lane_offset: input.f32()?,
            lane_end: input.f32()?,
            unit: input.f32()?,
            node_fraction: input.f32()?,
            connector_inner: input.f32()?,
            connector_outer: input.f32()?,
            ramp_end: input.f32()?,
            ramp_lateral: input.f32()?,
            ramp_longitudinal: input.f32()?,
            ramp_control: input.f32()?,
            ramp_drop: input.f32()?,
            ramp_depth: input.f32()?,
            gate_height: input.f32()?,
        })
    }
}
impl Value for RoadProjection {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.midpoint)?;
        float(out, self.degrees)?;
        float(out, self.heading_offset)?;
        float(out, self.slope_threshold)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            midpoint: input.f32()?,
            degrees: input.f32()?,
            heading_offset: input.f32()?,
            slope_threshold: input.f32()?,
        })
    }
}
impl Value for TrainMotion {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        float(out, self.speed_scale)?;
        float(out, self.step)?;
        float(out, self.zero)?;
        float(out, self.max_distance)?;
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        Ok(Self {
            speed_scale: input.f32()?,
            step: input.f32()?,
            zero: input.f32()?,
            max_distance: input.f32()?,
        })
    }
}

impl Value for RoadSignals {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(2u32.to_le_bytes());
        for row in self.patterns {
            out.extend(row);
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(2)?;
        let mut patterns = [[0; 32]; 2];
        for row in &mut patterns {
            row.copy_from_slice(input.take(32)?);
        }
        Ok(Self { patterns })
    }
}
impl Value for RoadGeometry {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        for table in [self.masks, self.reservations] {
            out.extend(12u32.to_le_bytes());
            for row in table {
                for cell in row {
                    out.extend(cell.to_le_bytes());
                }
            }
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        let mut tables = [[[0; 4]; 12]; 2];
        for table in &mut tables {
            input.rows(12)?;
            for row in table {
                for cell in row {
                    *cell = input.u32()?;
                }
            }
        }
        Ok(Self {
            masks: tables[0],
            reservations: tables[1],
        })
    }
}
impl Value for AmbientDefaults {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        out.extend(4u32.to_le_bytes());
        for ship in self.ships {
            let id: u32 = match ship {
                ShipModel::Liner => 0,
                ShipModel::Cruise => 1,
                ShipModel::Cargo => 2,
                ShipModel::Tanker => 3,
            };
            out.extend(id.to_le_bytes());
        }
        out.extend(self.sequence_tick.to_le_bytes());
        float(out, self.rope_length)
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        input.rows(4)?;
        let mut ships = [ShipModel::Liner; 4];
        for ship in &mut ships {
            *ship = match input.u32()? {
                0 => ShipModel::Liner,
                1 => ShipModel::Cruise,
                2 => ShipModel::Cargo,
                3 => ShipModel::Tanker,
                _ => return Err(Error::Invalid("unknown ship role reference")),
            };
        }
        Ok(Self {
            ships,
            sequence_tick: input.u32()?,
            rope_length: input.f32()?,
        })
    }
}

impl Value for data::CatalogLabels {
    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        if self.rows.is_empty() || self.rows.len() > 45 {
            return Err(Error::Invalid("label row limit"));
        }
        out.extend((self.rows.len() as u32).to_le_bytes());
        for row in &self.rows {
            for key in row {
                if key.0 as usize >= crate::executable::text::UI_TEXT_KEYS {
                    return Err(Error::Invalid("text key outside canonical namespace"));
                }
                out.extend(key.0.to_le_bytes());
            }
        }
        Ok(())
    }
    fn decode(input: &mut Input<'_>) -> Result<Self> {
        let count = input.u32()? as usize;
        if count == 0 || count > 45 {
            return Err(Error::Invalid("label row limit"));
        }
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            let mut row = [crate::executable::text::TextKey(0); 2];
            for key in &mut row {
                let id = input.u32()?;
                if id as usize >= crate::executable::text::UI_TEXT_KEYS {
                    return Err(Error::Invalid("text key outside canonical namespace"));
                }
                *key = crate::executable::text::TextKey(id);
            }
            rows.push(row);
        }
        Ok(Self { rows })
    }
    fn validate(&self, id: ItemId) -> Result<()> {
        let count = if id == data::BUSINESS_LABELS.id() {
            45
        } else if id == data::COMMODITY_LABELS.id() {
            32
        } else {
            return Err(Error::Invalid("unknown label catalogue"));
        };
        if self.rows.len() != count {
            return Err(Error::Invalid("catalogue label row count"));
        }
        Ok(())
    }
}
