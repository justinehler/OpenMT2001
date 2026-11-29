//! Native load-stage structural actions, before derived city rebuilds.
use crate::{
    clock::Clock,
    live_commands::{self, Command, Event},
    save::{SaveFile, SavedScheduled},
    scheduler::ClockDomain,
};

pub(super) struct QueuedCommand {
    pub command: Command,
    pub domain: ClockDomain,
    pub queue_due: u32,
    pub admission_due: u32,
    pub direct: bool,
    pub immediate: bool,
}

impl QueuedCommand {
    /// Load is a consumer, not a new submission: do not reserve a construction
    /// rectangle again, add the local routing delay, or drain other queue rows.
    pub fn restore(
        self,
        queue: &mut live_commands::Queue,
        mut apply: impl FnMut(&Command) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.immediate {
            apply(&self.command)
        } else {
            queue.restore_queued(
                self.command,
                self.domain,
                self.queue_due,
                self.admission_due,
                self.direct,
            );
            Ok(())
        }
    }
}

pub(super) fn decode(
    save: &SaveFile<'_>,
    event: &SavedScheduled<'_>,
    offset: usize,
    clock: &crate::save::SavedClock,
    defer_to_runtime: bool,
) -> Result<Option<QueuedCommand>, String> {
    let Some(packet) = event.packet else {
        return Ok(None);
    };
    let word = |bytes: &[u8], at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    if !matches!(word(packet, 4), 0x0f | 0x10 | 0x11 | 0x12 | 0x15 | 0x1a) {
        return Ok(None);
    }
    let domain = match word(event.header, 4) {
        0 => ClockDomain::Total,
        1 => ClockDomain::Normal,
        _ => return Err("saved queue record has invalid clock domain".into()),
    };
    let due = word(event.header, 8);
    let outer_immediate = due == u32::MAX
        || match domain {
            ClockDomain::Total => due == clock.timing[0],
            ClockDomain::Normal => (due as i32) <= (clock.timing[1] as i32),
        };
    let admission_due = word(packet, 12);
    let readmitted =
        outer_immediate && super::native_future_packet_due(admission_due, clock.timing[0]);
    // A future inner -1 recursively readmits itself through480900/450a30;
    // it never reaches the command switch. Reject that invalid recursion.
    if outer_immediate && admission_due == u32::MAX && admission_due > clock.timing[0] {
        return Err("saved structural packet has recursive immediate inner deadline".into());
    }
    // Modern record9 replaces this native queue after preparation. Keep its
    // verified actions pending here so the runtime consumer runs them once.
    let immediate = outer_immediate && !readmitted && !defer_to_runtime;
    if immediate
        && (!super::immediate_open_after_required_records(save, offset)
            || !save
                .sections
                .iter()
                .any(|s| s.tag == 0x800 && s.offset < offset)
            || save
                .sections
                .iter()
                .any(|s| matches!(s.tag, 0x40000 | 0x200000) && s.offset < offset))
    {
        return Err(
            "saved immediate structural action requires original pools-before-queue order".into(),
        );
    }
    Ok(Some(QueuedCommand {
        command: super::saved_command(packet)?,
        domain: if readmitted {
            ClockDomain::Total
        } else {
            domain
        },
        queue_due: if readmitted { admission_due } else { due },
        admission_due,
        direct: false,
        immediate,
    }))
}

/// Use the same world consumers as Runtime::apply_with_announcement. The
/// original load stream has not enabled8b22dc accounting callbacks or801dec
/// demand notifications yet. Host feedback observes already-completed stores.
pub(super) fn apply(
    command: &Command,
    city: &mut crate::level_startup::City,
    roster: &mut crate::level_startup::Roster,
    clock: &Clock,
    image: &crate::pe::PeImage<'_>,
    geometry: &mut impl crate::building_pool::GeometryBinding,
    mut presentation: Option<&mut Vec<crate::economy::AccountPosting>>,
) -> Result<(), String> {
    let current = roster
        .manager
        .players
        .iter()
        .position(|p| p.reference == roster.status.current_player);
    let context = live_commands::Context {
        image,
        clock,
        accounting_enabled: false,
        notifications: false,
        tutorial_state: 0,
        network_enabled: false,
        network_override: false,
        utility_factor: city.settings.selected_income().multiplier,
    };
    let event = |event| match event {
        Event::AccountPosted(posting) => {
            if current == Some(posting.player)
                && posting.amount != 0.
                && let Some(calls) = presentation.as_deref_mut()
            {
                calls.push(posting);
            }
            Ok(())
        }
        // The live host materializes appearance with scene assembly and
        // refreshes unselected controls from the authoritative city snapshot.
        Event::Construction(
            crate::construction::Event::Appearance(_)
            | crate::construction::Event::RefreshInterface,
        )
        | Event::Demolition(
            crate::demolition::Call::RefreshInterface
            | crate::demolition::Call::RefreshBuilding { .. },
        )
        | Event::Detach(crate::business_detach::Call::RefreshBuilding { .. }) => Ok(()),
        //420500 rejects notice kind3 before insertion, even for another owner.
        Event::DemolitionNotice { .. } => Ok(()),
        other => Err(format!(
            "saved immediate construction callback {other:?} lacks load-stage owner"
        )),
    };
    match command {
        Command::Build(command) => {
            live_commands::build(command, city, &context, geometry, event).map(|_| ())
        }
        Command::Demolish(command) => {
            live_commands::demolish(command, city, roster, &context, event)
        }
        _ => Err("saved construction consumer received another command family".into()),
    }?;
    roster.publish_accounts(city)
}

#[cfg(test)]
pub(super) mod tests;
