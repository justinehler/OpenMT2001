//! The network portion of runtime End (0x4ba232) and local removal (0x48ca7c).
use crate::{
    hourly, network::SessionLink, player_elimination::Call, player_manager::Player, scheduler,
    timers::Task,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    TerminateSession,
    CloseTransport,
    ClearFlags,
    DisableTask,
}

// Observe only completed effects. Production supplies a no-op; tests inspect
// the live transport owner, policy flags and retained task at these boundaries.
struct End<'a, F> {
    connected: &'a mut Option<SessionLink>,
    task: Option<usize>,
    timers: &'a mut [Task],
    scheduler: &'a mut scheduler::Controls,
    hourly: &'a mut hourly::Controls,
    observe: F,
}

impl<F: FnMut(Effect, &[Task], &scheduler::Controls, &hourly::Controls)> End<'_, F> {
    fn observed(&mut self, effect: Effect) {
        (self.observe)(effect, self.timers, self.scheduler, self.hourly);
    }
    fn local_network(&mut self) {
        if self.connected.take().is_some() {
            self.observed(Effect::CloseTransport);
            self.scheduler.network_enabled = false;
            self.scheduler.network_override = false;
            self.hourly.network_enabled = false;
            self.hourly.network_override = false;
            self.observed(Effect::ClearFlags);
        }
    }
    fn validate_task(&self) -> Result<(), String> {
        if self.task.is_some_and(|index| index >= self.timers.len()) {
            return Err("local command timer outside manager".into());
        }
        Ok(())
    }
    fn disable_task(&mut self) -> Result<(), String> {
        crate::player_elimination::finish_local(self.task, self.timers)?;
        self.observed(Effect::DisableTask);
        Ok(())
    }
    fn runtime(&mut self, players: &[Player]) -> Result<(), String> {
        let Some(connection) = self.connected.as_ref() else {
            return Ok(());
        };
        // Validate the only fallible local cleanup before retiring or dropping
        // the link. A failed End retains its owner and can retry with the timer
        // restored, while a successful End keeps its original effect order.
        self.validate_task()?;
        if connection.commands.is_host() {
            let mut humans = 0;
            // The original scans six allocated slots, including an active
            // observer (kind 2). It excludes only AI (kind 1) and inactive rows.
            for player in players.iter().take(crate::network::SLOTS) {
                let active = player
                    .bytes
                    .get(0x10)
                    .ok_or("End player active byte missing")?;
                if *active == 0 {
                    continue;
                }
                let kind = player
                    .bytes
                    .get(0x154..0x158)
                    .ok_or("End player kind missing")?;
                if kind != 1u32.to_le_bytes() {
                    humans += 1;
                }
            }
            if humans == 1 {
                // 0x4e10c0 terminates the session before local phase cleanup.
                // Retiring the captured modern attempt closes its listener and
                // all transports and invalidates its session/binding at once.
                connection
                    .worker
                    .gameplay_owner()
                    .retire(connection.binding.attempt())
                    .map_err(|error| error.to_string())?;
                self.observed(Effect::TerminateSession);
                // 0x450160, called by terminate, clears the phase and disables
                // its retained task before the outer End repeats local cleanup.
                self.local_network();
                self.disable_task()?;
            }
        }
        // 0x4ba280 always follows with 0x4e1db0(0), then 0x450470.
        self.local_network();
        self.disable_task()
    }
    fn elimination(&mut self, call: Call) -> Result<(), String> {
        match call {
            Call::NetworkFinalize => {
                self.validate_task()?;
                self.local_network();
            }
            Call::FinishLocal => self.disable_task()?,
            _ => return Err("unrelated elimination effect in network End".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/// Result and confirmed Options quit enter the same roster-aware End. Leave
/// offline behavior unchanged; an eliminated local player already ended here.
pub fn end_connected(
    connected: &mut Option<SessionLink>,
    players: &[Player],
    task: Option<usize>,
    timers: &mut [Task],
    scheduler: &mut scheduler::Controls,
    hourly: &mut hourly::Controls,
) -> Result<(), String> {
    End {
        connected,
        task,
        timers,
        scheduler,
        hourly,
        observe: |_, _: &[Task], _: &scheduler::Controls, _: &hourly::Controls| {},
    }
    .runtime(players)
}

/// Removal is deliberately separate: no human count or session termination.
/// Finish each event synchronously, before the following event/queued command.
pub(super) fn elimination_end(
    call: Call,
    connected: &mut Option<SessionLink>,
    task: Option<usize>,
    timers: &mut [Task],
    scheduler: &mut scheduler::Controls,
    hourly: &mut hourly::Controls,
) -> Result<(), String> {
    End {
        connected,
        task,
        timers,
        scheduler,
        hourly,
        observe: |_, _: &[Task], _: &scheduler::Controls, _: &hourly::Controls| {},
    }
    .elimination(call)
}
