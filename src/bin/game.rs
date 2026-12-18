#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
//! Native boot host. Shared simulation and asset modules do not depend on it.
// Session dependencies that moved into the library (#99); kept nameable as
// crate::<module> in the binary.
use openmt2001::{
    build_panel, campaign_store, compatibility, human_dialog, result_controller, save_menu,
    session::business_operations, skirmish_maps, tutorial_two_interaction,
};
// Panel and report state that moved into the library (#99).
#[cfg(test)]
use openmt2001::auction_controls;
use openmt2001::{city_people, player_info};
// The acyclic interface layer lives in crates/frontend (#99); kept nameable
// as crate::<module> in the binary.
use openmt_frontend::frame_profile;
use openmt_frontend::{
    auction_audio, auction_bridge, auction_notice, auction_panel, auction_scene, audio_bus,
    autosave_notice, block_information, block_sidewalk_labels, board_selection,
    business_adjustment, business_edit, business_view, cash_arrow, category_distance, chat_panel,
    chimney_smoke_scene, city_ownership, city_prestige, city_pulse_scene, city_rights, comparison,
    controller_hints, cursor, desktop_quit, dust_scene, engine_settings_button, engine_settings_ui,
    era_audio, event_list, fps_overlay, frame_target, game_options, gamepad, gameplay_sound,
    landlord_medallions, locator, market_share_panel, modal_frame, navigation, notice_panel,
    object_scene, ownership_badges, pause_banner, people_scene, preferred_token, present, profile,
    profile_settings, prompt, render_settings, result_presentation, save_appearance, save_dialog,
    scenarios, screenshot_toast, selection, settings_menu, smooth_motion, spectator_overlay,
    static_detail, stats_panel, strategic_scene, tooltip, transport_audio, transport_scene,
    tree_scene, tutorial_visual, ui, ui_text, utility_report, vehicle_scene,
};
#[cfg(test)]
use openmt_frontend::{music_gain, saved_current_player};
// The Host and session modules live in crates/headless and build without
// intro or the interface layer (#99); kept nameable as crate::<module>.
use openmt_headless::{fresh_city, live_host, process_dispatch, session_save};
#[path = "frontend/app.rs"]
mod app;
#[cfg(test)]
#[path = "frontend/building_models_tests.rs"]
mod building_models_tests;
#[path = "frontend/card_panel.rs"]
pub mod card_panel;
#[path = "frontend/desktop_entry.rs"]
mod desktop_entry;
#[path = "frontend/headless.rs"]
mod headless;
#[path = "frontend/intro.rs"]
mod intro;
#[path = "frontend/load.rs"]
mod load;
#[cfg(target_os = "macos")]
#[path = "frontend/macos_log.rs"]
mod macos_log;
#[path = "frontend/menu.rs"]
mod menu;
#[path = "frontend/multiplayer_launch.rs"]
mod multiplayer_launch;
#[path = "frontend/navigator.rs"]
mod navigator;
#[path = "frontend/singleplayer.rs"]
mod singleplayer;
#[path = "frontend/skirmish_roster.rs"]
mod skirmish_roster;
#[path = "frontend/skirmish_setup.rs"]
mod skirmish_setup;
#[path = "frontend/stop_report.rs"]
mod stop_report;
#[path = "frontend/time_panel.rs"]
pub mod time_panel;
#[cfg(any(windows, test))]
mod windows_log;

fn main() -> std::process::ExitCode {
    // Capture the launch context before parsing or Finder log redirection, so
    // invalid shortcut arguments still have a visible error destination.
    let mut launch = openmt2001::player_config::native::Launch::from_process();
    // Attach before even --help/headless parsing; preserve inherited pipes/files.
    #[cfg(windows)]
    if let Err(error) = windows_log::initialize() {
        eprintln!("Cannot open the OpenMT2001 log: {error}");
        if openmt2001::player_config::native::Launch::from_process().show_fatal_dialog() {
            windows_log::show_error(&format!("Cannot open the OpenMT2001 log: {error}"));
        }
    }
    // Information flags return before any log, setup helper or game-file access.
    let options = if std::env::args().nth(1).as_deref() == Some("headless") {
        None
    } else {
        match app::parse_args(std::env::args().skip(1)) {
            Ok(app::CommandLine::Version) => {
                println!("{}", app::version_line());
                return std::process::ExitCode::SUCCESS;
            }
            Ok(app::CommandLine::Help) => {
                println!("{}", app::HELP);
                return std::process::ExitCode::SUCCESS;
            }
            Ok(app::CommandLine::DesktopEntry(action)) => return desktop_entry::run(action),
            Ok(app::CommandLine::Run(options)) => Some(*options),
            Err(error) => {
                eprintln!("{error}");
                if launch.show_fatal_dialog() {
                    openmt2001::player_config::native::show_error(&error.to_string());
                }
                return std::process::ExitCode::FAILURE;
            }
        }
    };
    if let Some(result) = openmt2001::player_config::disc::progress::process() {
        return result;
    }
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() != Some("headless")
        && let Err(error) = macos_log::initialize()
    {
        eprintln!("Cannot open the OpenMT2001 log: {error}");
    }
    eprintln!("{}", openmt_frontend::build_info::startup_line());
    if std::env::args().nth(1).as_deref() == Some("headless") {
        std::process::exit(headless::main(std::env::args().skip(2)));
    }
    match app::run(&mut launch, options.expect("native launch options")) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            // A game that stopped while running has its own plain message; the
            // first-run rewrites below speak of drivers and folders.
            let message = if error.downcast_ref::<stop_report::Stopped>().is_some() {
                error.to_string()
            } else {
                openmt2001::player_config::plain_error::plain(&error.to_string())
            };
            eprintln!("{message}");
            if launch.show_fatal_dialog() {
                #[cfg(windows)]
                windows_log::show_error(&message);
                #[cfg(not(windows))]
                openmt2001::player_config::native::show_error(&message);
            }
            std::process::ExitCode::from(
                error
                    .downcast_ref::<openmt2001::player_config::native::SetupFailure>()
                    .map_or(1, |error| error.exit_code),
            )
        }
    }
}

#[cfg(all(test, feature = "capture"))]
use openmt_frontend::capture_test;

#[cfg(test)]
use openmt_headless::session_validation;

#[path = "frontend/consumer_polls.rs"]
pub mod consumer_polls;

#[path = "frontend/build_view.rs"]
mod build_view;

#[cfg(test)]
#[path = "frontend/rental_turnover.rs"]
mod rental_turnover;

#[cfg(test)]
#[path = "frontend/scenario_three_play.rs"]
mod scenario_three_play;

// Tests of interface-layer modules (crates/frontend) that need the Host, the
// Session harness or intro, so they build with the game binary (#99).
#[cfg(test)]
#[path = "frontend/era_audio_host_tests.rs"]
mod era_audio_host_tests;
#[cfg(test)]
#[path = "frontend/locator_host_tests.rs"]
mod locator_host_tests;
#[cfg(test)]
#[path = "frontend/property_panel_test.rs"]
mod locator_property_panel_tests;
#[cfg(test)]
#[path = "frontend/transport_audio_host_tests.rs"]
mod transport_audio_host_tests;

// Host and session tests that need intro, the game's menus or panels, so they
// build with the game binary (#99). Each wrapper stands in for the module the
// test file was a child of, so its `use super::*` still resolves; its
// `#[path]` directory is where the test files are.
#[cfg(test)]
#[path = "frontend"]
mod fresh_city_result_host_tests {
    #[allow(unused_imports)]
    pub use crate::fresh_city::result::*;
    #[allow(unused_imports)]
    use crate::fresh_city::{CommandAssets, Session};
    #[allow(unused_imports)]
    use openmt2001::level_script::random::zero_to as random_zero_to;
    #[allow(unused_imports)]
    use openmt2001::{
        business_binding, level_script, level_startup, lua4::Value, outcome_notice::Sequence,
    };
    #[path = "fresh_city/performance_tests.rs"]
    mod performance_tests;
}
#[cfg(test)]
#[path = "frontend/live_host/camera_bridge/autosave_producer_failure_tests.rs"]
mod live_host_autosave_producer_failure_host_tests;
#[cfg(test)]
#[path = "frontend"]
mod live_host_process_host_tests {
    #[allow(unused_imports)]
    pub use crate::live_host::*;
    #[path = "live_host"]
    mod camera_session_service {
        #[allow(unused_imports)]
        use crate::live_host::camera_bridge::{RequestError, SessionCall, SessionReply};
        #[allow(unused_imports)]
        pub use crate::live_host::camera_session_service::*;
        #[allow(unused_imports)]
        use openmt2001::session::Session;
        #[path = "camera_session_service/process_tests.rs"]
        mod process_tests;
        #[path = "camera_session_service/resident_tests.rs"]
        mod resident_tests;
        #[path = "camera_session_service/tests.rs"]
        mod tests;
    }
}
#[cfg(test)]
#[path = "frontend"]
mod session_save_host_tests {
    #[allow(unused_imports)]
    pub use crate::session_save::*;
    #[allow(unused_imports)]
    use openmt2001::session::Session;
    #[allow(unused_imports)]
    use openmt2001::{
        live_commands::Command,
        save::{SaveFile, extension, writer},
    };
    #[cfg(feature = "capture")]
    #[path = "session_save_auction_test.rs"]
    pub mod auction_test;
    #[path = "session_save_player_allocation_test.rs"]
    mod player_allocation_test;
    #[path = "session_save_terms_test.rs"]
    mod terms_test;
    #[path = "session_save_tests.rs"]
    mod tests;
}
#[cfg(test)]
#[path = "frontend/tutorial_completion_tests.rs"]
mod tutorial_completion_tests;
#[cfg(test)]
#[path = "frontend"]
mod fresh_city_scenarios_host_tests {
    #[allow(unused_imports)]
    pub use crate::fresh_city::*;
    #[path = ""]
    mod scenarios {
        #[allow(unused_imports)]
        pub use crate::fresh_city::scenarios::*;
        #[allow(unused_imports)]
        use openmt2001::lua4::Runtime;
        #[allow(unused_imports)]
        use std::path::Path;
        #[path = "session_scenarios_tests.rs"]
        mod tests;
    }
}

#[cfg(test)]
#[path = "frontend/business_trade_completion_tests.rs"]
mod business_trade_completion_tests;

#[cfg(test)]
#[path = "frontend/property_offer_submission_tests.rs"]
mod property_offer_submission_tests;
