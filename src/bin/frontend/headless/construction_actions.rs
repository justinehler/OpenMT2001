//! Shared planner form and production confirmation for scripted human builds.
use super::actions::Outcome;
use crate::fresh_city::{CommandAssets, Session};
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// The planner lists the special whole-group Hotel (row 43) under the
/// residential kind although its catalog type word is the retail zero;
/// `inspect_build` admits row 43 only for kind 1.
fn request_kind(business: u32, catalog_type: u32) -> u32 {
    if business == 43 { 1 } else { catalog_type }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    session: &mut Session<'_>,
    assets: &CommandAssets<'_, '_>,
    category: u32,
    business: u32,
    size: Option<[i32; 2]>,
    height: Option<i32>,
    quality: u8,
    complete_drag: impl FnOnce(&mut Session<'_>) -> Result<[i32; 3], String>,
) -> Result<Outcome, String> {
    let index = category as usize;
    if session.planning_exits(index)? {
        return Ok(Outcome::Refused("the planner closes for this block".into()));
    }
    match openmt2001::build_panel::Context::from_session(session, index)?.entry() {
        openmt2001::build_panel::Entry::Open => (),
        openmt2001::build_panel::Entry::Exit => {
            return Ok(Outcome::Refused("the planner closes for this block".into()));
        }
        openmt2001::build_panel::Entry::Message { text, .. } => {
            return Ok(Outcome::Refused(format!(
                "the planner shows message {text}"
            )));
        }
    }
    let info = *session
        .world
        .catalog
        .info
        .row(business as usize)
        .ok_or("business type outside the catalog")?;
    if info[0x30] == 0 {
        return Ok(Outcome::Refused(format!(
            "business type {business} is not available"
        )));
    }
    let kind = request_kind(business, word(&info, 0x0c));
    let (min_area, max_area, max_side) = (
        word(&info, 0x38) as i32,
        word(&info, 0x3c) as i32,
        word(&info, 0x40) as i32,
    );
    let height = height.unwrap_or(word(&info, 0x48) as i32);
    // Footprints the catalog admits, smallest first (the cheapest lot).
    let mut sizes: Vec<[i32; 2]> = match size {
        Some(size) => vec![size],
        None => (1..=6)
            .flat_map(|w| (1..=6).map(move |d| [w, d]))
            .filter(|&[w, d]| (min_area..=max_area).contains(&(w * d)) && w.max(d) <= max_side)
            .collect(),
    };
    sizes.sort_by_key(|&[w, d]| (w * d, w.abs_diff(d)));
    let occupancy: [u8; 49] = session.world.categories[index][0x9c..0xcd]
        .try_into()
        .unwrap();
    let mut chosen = None;
    'search: for [width, depth] in sizes {
        for x in 0..=7 - width {
            for y in 0..=7 - depth {
                let rectangle = [x, y, x + width - 1, y + depth - 1];
                if !openmt2001::building_pool::can_place(&occupancy, rectangle) {
                    continue;
                }
                let proposal = openmt2001::build_panel::Request {
                    category: category as i32,
                    origin: [x, y],
                    size: [width, depth],
                    height,
                    packed_model: 0,
                    kind,
                    quality,
                    displayed_quote: 0.,
                    business,
                };
                match session.plan_build(&proposal, assets, false, |event| {
                    Err(format!(
                        "paused worker received immediate command effect {event:?}"
                    ))
                }) {
                    Ok(Some(quote)) if quote.placement_allowed && quote.preview.is_some() => {
                        chosen = Some(rectangle);
                        break 'search;
                    }
                    Ok(None) => return Ok(Outcome::Refused("the planner closed".into())),
                    Ok(Some(_)) => (),
                    Err(error) => return Ok(Outcome::Refused(error)),
                }
            }
        }
    }
    let Some(rectangle) = chosen else {
        return Ok(Outcome::Refused(format!(
            "no free lot on block {category} fits business {business}"
        )));
    };
    // BuildDrag: the completed footprint draws the placement choices.
    let choices = complete_drag(session)?;
    let era = openmt2001::building_styles::bank(session.world.clock.calendar[2]);
    let variants = session
        .era_styles
        .get(era)
        .ok_or("build era outside the parameter banks")?
        .qualities[usize::from(quality)]
    .clone();
    let mut form = openmt2001::build_panel::Form {
        category: category as i32,
        rectangle,
        height,
        quality: usize::from(quality),
        choices,
        variants,
        kind,
        business,
        displayed_quote: 0.,
    };
    let quote_request = match form.request(false, true, true)? {
        Ok(request) => request,
        Err(blocked) => return Ok(Outcome::Refused(format!("planner form: {blocked:?}"))),
    };
    let quote = match session.plan_build(&quote_request, assets, false, |event| {
        Err(format!(
            "paused worker received immediate command effect {event:?}"
        ))
    }) {
        Ok(Some(quote)) => quote,
        Ok(None) => return Ok(Outcome::Refused("the planner closed".into())),
        Err(error) => return Ok(Outcome::Refused(error)),
    };
    form.displayed_quote = quote.total;
    let request = match form.request(
        quote.category_locked,
        quote.affordable,
        quote.preview.is_some(),
    )? {
        Ok(request) => request,
        Err(blocked) => {
            return Ok(Outcome::Refused(format!(
                "confirm blocked ({blocked:?}) at quote {}",
                quote.total
            )));
        }
    };
    match session.plan_build(&request, assets, true, |event| {
        Err(format!(
            "paused worker received immediate command effect {event:?}"
        ))
    }) {
        Ok(Some(result)) if result.submitted => Ok(Outcome::Applied(format!(
            "business {business} at {rectangle:?} h{height} on block {category}, quote {}",
            result.total
        ))),
        Ok(Some(result)) => Ok(Outcome::Refused(format!(
            "not admitted at quote {} (locked {}, placement {}, affordable {})",
            result.total, result.category_locked, result.placement_allowed, result.affordable
        ))),
        Ok(None) => Ok(Outcome::Refused("the planner closed".into())),
        Err(error) => Ok(Outcome::Refused(error)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn planner_confirmation_keeps_selected_model_and_cash_guard() {
        use openmt2001::build_panel::{Blocked, Form, placement_choices};
        let mut state = 1;
        let choices = placement_choices(&mut state, [2, 2, 2]).unwrap();
        assert_ne!(state, 1);
        let form = Form {
            category: 8,
            rectangle: [1, 2, 2, 4],
            height: 3,
            quality: 0,
            choices,
            variants: vec![0, 16],
            kind: 0,
            business: 12,
            displayed_quote: 1250.,
        };
        assert_eq!(
            form.request(false, false, true).unwrap(),
            Err(Blocked::Cash)
        );
        assert_eq!(
            form.request(true, true, true).unwrap(),
            Err(Blocked::CategoryLocked)
        );
        let request = form.request(false, true, true).unwrap().unwrap();
        assert_eq!(
            (request.origin, request.size, request.height),
            ([1, 2], [2, 3], 3)
        );
        assert_eq!((request.business, request.displayed_quote), (12, 1250.));
        assert_eq!(
            request.packed_model,
            form.variants[(choices[0] % 2) as usize] + (((choices[0] / 2) as u32) << 16)
        );
    }
}

#[cfg(test)]
mod request_kind_tests {
    use super::request_kind;

    #[test]
    fn hotel_is_requested_as_residential_and_other_rows_use_their_catalog_type() {
        assert_eq!(request_kind(43, 0), 1);
        assert_eq!(request_kind(42, 1), 1);
        assert_eq!(request_kind(44, 2), 2);
        assert_eq!(request_kind(5, 0), 0);
    }
}
