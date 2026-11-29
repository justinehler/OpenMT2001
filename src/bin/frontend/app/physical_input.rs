use crate::intro::process_frontend::{PhysicalInputError, PhysicalSample};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Diagnostics {
    reported_gates: HashSet<String>,
}

/// Fatal errors reach main's normal stderr log once, after run_app exits.
pub(crate) fn fatal(cause: String) -> String {
    format!("ERROR physical input: {cause}")
}

impl Diagnostics {
    /// Keep diagnostics across batches: a persistent bad gate must not flood
    /// the frame log, and a different failure must still report its own cause.
    pub(crate) fn drain(
        &mut self,
        samples: impl IntoIterator<Item = PhysicalSample>,
        mut dispatch: impl FnMut(PhysicalSample) -> Result<bool, PhysicalInputError>,
        mut log: impl FnMut(&str),
    ) -> Result<bool, String> {
        let mut fresh = false;
        for sample in samples {
            match dispatch(sample) {
                Ok(pressed) => fresh |= pressed,
                Err(PhysicalInputError::GateRead { gate, cause }) => {
                    let line = format!("WARN physical input: skipped event ({gate} gate): {cause}");
                    if self.reported_gates.insert(line.clone()) {
                        log(&line);
                    }
                }
                Err(PhysicalInputError::Fatal(cause)) => return Err(fatal(cause)),
            }
        }
        Ok(fresh)
    }
}
