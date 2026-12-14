//! Recovery from an incomplete direct End, never a successful result/award.
use super::*;

impl Intro {
    pub(super) fn recover_direct_end(&mut self, error: String) -> Result<(), String> {
        eprintln!("{error}");
        self.assets.end_menu_camera = None;
        self.retire_inspection();
        self.loading = None;
        self.last_sample = None;
        if let Some(menu) = &mut self.menu {
            menu.finish_result(crate::live_host::ResultMenu::Main)?;
            menu.cancel_input();
            self.end_failure = Some(menu.frontend_prompt_assets().prepare_error(
                &self.renderer,
                &format!("Press Enter or Escape to return to the menu. {error}"),
            )?);
            self.release_held_input();
        }
        Ok(())
    }
}

impl Intro {
    /// Shows the next notice about the player's own files in the same modal,
    /// one at a time, once the menu is up. Dismissing one shows the next.
    pub(super) fn show_user_notice(&mut self) -> Result<(), String> {
        if self.end_failure.is_some() || self.loading.is_some() || self.inspection.is_some() {
            return Ok(());
        }
        let Some(menu) = &mut self.menu else {
            return Ok(());
        };
        let next = menu
            .take_user_notice()
            .map(|text| ("Your files", text))
            .or_else(|| menu.take_network_notice());
        if let Some((title, text)) = next {
            eprintln!("[{title}] {text}");
            self.end_failure = Some(menu.frontend_prompt_assets().prepare_request(
                &self.renderer,
                notice_request(title, &text),
                [0., 0.],
                None,
            )?);
            self.notice_armed = Some(false);
            self.release_held_input();
        }
        Ok(())
    }
}

/// The modal for a plain-words notice: the engine's own title and words, one
/// button (the one the Load Game refusals use).
fn notice_request(title: &str, text: &str) -> crate::prompt::Request {
    let literal = |text: &str| -> std::sync::Arc<[u8]> {
        // Percent signs would be read as format escapes.
        text.bytes()
            .flat_map(|byte| {
                if byte == b'%' {
                    vec![byte, byte]
                } else {
                    vec![byte]
                }
            })
            .collect::<Vec<_>>()
            .into()
    };
    crate::prompt::Request {
        script: Some(crate::prompt::ScriptText {
            title: Some(literal(title)),
            body: Some(literal(text)),
            format_value: 0,
            timeout: false,
        }),
        dialog: Some(crate::human_dialog::Dialog {
            buttons: [0x59b, 0],
            button_count: 1,
            timeout: false,
            ..Default::default()
        }),
        title: 0,
        body: 0,
        dismissal_id: 0,
        card: None,
    }
}

pub(super) fn dismisses(event: &winit::event::WindowEvent) -> bool {
    use winit::{event::*, keyboard::*};
    match event {
        WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } => {
            event.state == ElementState::Pressed
                && !event.repeat
                && matches!(
                    event.logical_key,
                    Key::Named(NamedKey::Enter | NamedKey::Escape)
                )
        }
        WindowEvent::MouseInput {
            button: MouseButton::Left,
            state: ElementState::Released,
            ..
        } => true,
        _ => false,
    }
}

/// A left button press.
pub(super) fn presses(event: &winit::event::WindowEvent) -> bool {
    use winit::event::*;
    matches!(
        event,
        WindowEvent::MouseInput {
            button: MouseButton::Left,
            state: ElementState::Pressed,
            ..
        }
    )
}

/// A left button release.
pub(super) fn releases(event: &winit::event::WindowEvent) -> bool {
    use winit::event::*;
    matches!(
        event,
        WindowEvent::MouseInput {
            button: MouseButton::Left,
            state: ElementState::Released,
            ..
        }
    )
}

pub(super) fn consumes(event: &winit::event::WindowEvent) -> bool {
    use winit::event::WindowEvent;
    matches!(
        event,
        WindowEvent::KeyboardInput { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::Ime(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::event::{DeviceId, ElementState, MouseButton, WindowEvent};

    #[test]
    fn end_failure_modal_keeps_window_lifecycle_live_and_dismisses_on_release() {
        for event in [
            WindowEvent::Focused(false),
            WindowEvent::Resized([0, 0].into()),
            WindowEvent::CloseRequested,
        ] {
            assert!(!consumes(&event));
            assert!(!dismisses(&event));
        }
        for state in [ElementState::Pressed, ElementState::Released] {
            let event = WindowEvent::MouseInput {
                device_id: DeviceId::dummy(),
                state,
                button: MouseButton::Left,
            };
            assert!(consumes(&event));
            assert_eq!(dismisses(&event), state == ElementState::Released);
        }
    }

    #[test]
    fn a_notice_about_files_needs_a_press_before_a_release_answers_it() {
        let mouse = |state| WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button: MouseButton::Left,
        };
        assert!(presses(&mouse(ElementState::Pressed)) && !releases(&mouse(ElementState::Pressed)));
        assert!(
            releases(&mouse(ElementState::Released)) && !presses(&mouse(ElementState::Released))
        );
        // The release that ends the click which skipped the intro is still a
        // dismissing event on its own, which is why the notice is armed first.
        assert!(dismisses(&mouse(ElementState::Released)));
    }
}
