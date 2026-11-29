use super::{human_dialog_ui, prompt_queue};
use openmt2001::outcome_notice::Call;

/// Apply the synchronous result commands to the Host's retained modal state.
pub(super) fn outcome_ui(
    call: Call,
    prompts: &mut Vec<prompt_queue::Request>,
    callback_seen: &mut bool,
    outcome_context: &mut Option<u32>,
) -> Result<(), String> {
    match call {
        Call::Show => human_dialog_ui(prompts, 0x43be20, [0; 4], 0, None),
        Call::Pause | Call::Timers(_) => {
            Err("Outcome pause/timers reached presentation before Session application".into())
        }
        Call::Handler { callback, context } => {
            if callback == Some(0x48b490) {
                *callback_seen = true;
            }
            if let Some(context) = context {
                *outcome_context = Some(context);
            }
            prompts
                .iter_mut()
                .rev()
                .find_map(|r| r.dialog.as_mut())
                .ok_or("Outcome modal missing allocated prompt")?
                .outcome(call)
        }
        other => prompts
            .iter_mut()
            .rev()
            .find_map(|r| r.dialog.as_mut())
            .ok_or("Outcome modal missing allocated prompt")?
            .outcome(other),
    }
}
