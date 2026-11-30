//! Source operands for the engine's existing numeric script interface.
//! Matched symbols are accepted only after validating their numeric binder roles;
//! neither a native address nor a guessed section displacement identifies them.
use super::*;

pub(crate) fn discover(raw: &RawPe<'_>, symbols: &[&str]) -> Result<Vec<f32>, String> {
    let total = raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
        .try_fold(0usize, |n, s| n.checked_add(s.raw.len));
    if total.is_none_or(|n| n > MAX_CODE) || symbols.is_empty() || symbols.len() > MAX_RECORDS {
        return Err("script numeric discovery bound exceeded".into());
    }
    let mut values = vec![None; symbols.len()];
    let mut graph = None;
    for section in raw
        .sections()
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
    {
        let bytes = raw.file_at(section.raw)?;
        let start = raw
            .base()
            .0
            .checked_add(section.rva)
            .ok_or("code address overflow")?;
        let mut offset = 0;
        while offset < bytes.len() {
            let Some((call, length)) =
                numeric_call(&bytes[offset..], UserVa(start + offset as u32))
            else {
                offset += 1;
                continue;
            };
            offset += length;
            let Ok(name) = name_at(raw, call.name, MAX_NAME) else {
                continue;
            };
            let Some(index) = symbols.iter().position(|symbol| symbol.as_bytes() == name) else {
                continue;
            };
            match graph {
                None => {
                    validate_graph(raw, call.graph)?;
                    graph = Some(call.graph);
                }
                Some(previous) if previous != call.graph => {
                    return Err("ambiguous script numeric binding graph".into());
                }
                _ => {}
            }
            let value = f32::from_bits(call.bits);
            if !value.is_finite() {
                return Err("malformed script numeric operand".into());
            }
            if values[index].replace(value).is_some() {
                return Err("ambiguous script numeric operand".into());
            }
        }
    }
    values
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "missing script numeric operand".into())
}
