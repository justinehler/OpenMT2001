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
                &format!("{error}\nPress Enter or Escape to return to the menu."),
            )?);
        }
        Ok(())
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
}
