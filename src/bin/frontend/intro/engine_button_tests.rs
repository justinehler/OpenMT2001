//! The Engine Settings button through the real Intro window route: it opens the
//! panel from the main menu and from the Options screens (from the menu and in
//! a game), and is absent from live city play. Supplied assets only construct
//! the offscreen host; the city and menu state are invented.
use super::*;
use crate::frame_target::FramePresenter;
use winit::{
    dpi::PhysicalPosition,
    event::{DeviceId, ElementState, MouseButton, WindowEvent},
};

struct Offscreen<'a> {
    renderer: &'a Renderer,
    blit: crate::present::Blit,
}
impl FramePresenter for Offscreen<'_> {
    fn scene_view_format(&self) -> wgpu::TextureFormat {
        openmt2001::render::COLOR_FORMAT
    }
    fn image_binding(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        let sampler = self.renderer.device.create_sampler(&Default::default());
        self.blit.binding(&self.renderer.device, view, &sampler)
    }
}

const SIZE: [u32; 2] = [640, 480];

fn centre() -> PhysicalPosition<f64> {
    let [l, t, r, b] = crate::engine_settings_button::BUTTON_BOUNDS;
    PhysicalPosition::new(f64::from(l + r) / 2., f64::from(t + b) / 2.)
}

fn send(intro: &mut Intro, presenter: &Offscreen<'_>, event: WindowEvent) -> bool {
    intro.engine_settings_event(
        presenter,
        &event,
        SIZE,
        winit::keyboard::ModifiersState::empty(),
    )
}

/// Move onto `at` and click. Returns whether the press and the release were
/// both taken from the screen underneath.
fn click(intro: &mut Intro, presenter: &Offscreen<'_>, at: PhysicalPosition<f64>) -> [bool; 2] {
    let device_id = DeviceId::dummy();
    send(
        intro,
        presenter,
        WindowEvent::CursorMoved {
            device_id,
            position: at,
        },
    );
    [ElementState::Pressed, ElementState::Released].map(|state| {
        send(
            intro,
            presenter,
            WindowEvent::MouseInput {
                device_id,
                state,
                button: MouseButton::Left,
            },
        )
    })
}

fn close(intro: &mut Intro) {
    let store = intro.engine_store.clone();
    intro.engine_settings_ui.close(&store).unwrap();
    assert!(!intro.engine_settings_ui.visible());
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; menu and city state are invented"]
fn clicking_the_engine_settings_button_opens_the_panel_on_menu_and_options_screens_only() {
    cursor_input_tests::with_intro(|intro| {
        let renderer = pollster::block_on(Renderer::new(
            wgpu::InstanceDescriptor::new_without_display_handle(),
        ))
        .unwrap();
        let presenter = Offscreen {
            blit: crate::present::Blit::new(&renderer.device, openmt2001::render::COLOR_FORMAT),
            renderer: &renderer,
        };
        let on_button = centre();
        let elsewhere = PhysicalPosition::new(100., 100.);

        // Live city play, no Options screen: no button, nothing is taken.
        assert!(intro.inspection.is_some());
        assert!(!intro.engine_button_available());
        assert_eq!(click(intro, &presenter, on_button), [false, false]);
        assert!(!intro.engine_settings_ui.visible());

        // In-game Options (Continue, Save, Settings, Quit): the button opens it.
        intro.inspection.as_mut().unwrap().game_options.open = true;
        assert!(intro.engine_button_available());
        assert_eq!(click(intro, &presenter, elsewhere), [false, false]);
        assert!(!intro.engine_settings_ui.visible());
        assert_eq!(click(intro, &presenter, on_button), [true, true]);
        assert!(intro.engine_settings_ui.visible());
        assert!(
            !intro.engine_button_available(),
            "the panel replaces the button"
        );
        close(intro);

        // In-game Graphics Options.
        let view = intro.inspection.as_mut().unwrap();
        view.game_options.open = false;
        view.settings_menu.open_in_game();
        view.settings_menu.page = Some(crate::settings_menu::Page::Graphics);
        assert!(intro.engine_button_available());
        click(intro, &presenter, on_button);
        assert!(intro.engine_settings_ui.visible());
        close(intro);
        intro.inspection.as_mut().unwrap().settings_menu.page = None;
        assert!(!intro.engine_button_available());

        // Main menu, then its Options and Graphic Options screens.
        intro.inspection = None;
        intro
            .menu
            .as_mut()
            .unwrap()
            .participant_test_named_profile("Player");
        assert!(intro.engine_button_available());
        click(intro, &presenter, on_button);
        assert!(intro.engine_settings_ui.visible(), "main menu");
        close(intro);
        for page in [
            crate::settings_menu::Page::Main,
            crate::settings_menu::Page::Graphics,
        ] {
            let menu = intro.menu.as_mut().unwrap();
            menu.settings.open();
            menu.settings.page = Some(page);
            assert!(intro.engine_button_available(), "{page:?}");
            click(intro, &presenter, on_button);
            assert!(intro.engine_settings_ui.visible(), "{page:?}");
            close(intro);
        }

        // A menu screen that is not on the list gets no button.
        let menu = intro.menu.as_mut().unwrap();
        menu.settings.page = None;
        menu.load.visible = true;
        assert!(!intro.engine_button_available());
        assert_eq!(click(intro, &presenter, on_button), [false, false]);
    });
}
