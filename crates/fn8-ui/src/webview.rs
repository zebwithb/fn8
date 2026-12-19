//! The Tauri app (feature `webview`): the window with the page of `ui/`, on top of
//! [`AppState`].

use std::sync::Arc;

use fn8_types::config::Theme;
use fn8_types::ipc::Screen;
use tauri::{Emitter, Manager};

use crate::app::{AppEvent, AppSink, AppState};
use crate::backend::Backend;
use crate::close_rule::CloseAction;
use crate::launch::open_backend;
use crate::types::{UI_EVENT, screen_hash};

/// Start the window with the [`crate::RealBackend`] of the current Windows user.
/// Starts `fn8.exe` first when its pipe is absent ([`open_backend`]). `updated`: the version
/// that `fn8-update.exe` just installed (`--updated <version>`). `screen`: the screen to open
/// (`--screen`).
pub fn run(
    updated: Option<String>,
    screen: Option<Screen>,
) -> Result<(), Box<dyn std::error::Error>> {
    let backend = open_backend(updated.is_some())?;
    run_with_backend(Arc::new(backend), updated, screen)?;
    Ok(())
}

/// Start the window with `backend`. Returns when the window closes.
///
/// The asset protocol serves only the clip folder (`$VIDEO/fn8` from
/// `tauri.conf.json`, plus the configured folder added here). The events of the app
/// ([`AppState::start`]) go to the window as the event [`UI_EVENT`]. `updated` is the version
/// of a finished update (the command `take_updated`).
/// `screen`: the screen that the window opens on, when it names one.
/// A close of the window while exports run or wait hides the window; the app exits after the
/// last job ([`crate::CloseRule`]). Each other exit of the app (an empty queue, an update that
/// installs, the system, `Exit` in the tray of the recorder) cancels the export jobs and
/// waits until the running export stopped and deleted its `.part` file.
pub fn run_with_backend(
    backend: Arc<dyn Backend>,
    updated: Option<String>,
    screen: Option<Screen>,
) -> Result<(), tauri::Error> {
    let app_state = AppState::new(Arc::clone(&backend), updated);
    let start_screen = std::sync::Mutex::new(screen);

    let app = tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            let folder = backend.clip_folder();
            app.asset_protocol_scope().allow_directory(&folder, true)?;
            // The cached pictures of the clip cards (WP-U14), not the folders below.
            if let Some(thumbs) = backend.thumb_folder() {
                app.asset_protocol_scope().allow_directory(&thumbs, false)?;
            }

            let handle = app.handle().clone();
            let shell: AppSink = Arc::new(move |event: AppEvent| match event {
                AppEvent::Ui(event) => {
                    let what = match &event {
                        crate::UiEvent::MicLevel { .. } => "the mic level",
                        crate::UiEvent::UpdateProgress { .. } => "the download progress",
                        crate::UiEvent::PcCheck { .. } => "the PC check",
                        _ => "an event",
                    };
                    if let Err(err) = handle.emit(UI_EVENT, event) {
                        tracing::warn!("cannot send {what} to the window: {err}");
                    }
                }
                AppEvent::ShowWindow { screen } => show_window(&handle, screen),
                AppEvent::HideWindow => {
                    if let Some(window) = handle.get_webview_window("main")
                        && let Err(err) = window.hide()
                    {
                        tracing::warn!("cannot hide the window: {err}");
                    }
                }
                AppEvent::Exit => handle.exit(0),
            });
            app.state::<Arc<AppState>>().start(shell);

            if let Some(window) = app.get_webview_window("main") {
                let dark = match backend.read_config().map(|c| c.ui.theme) {
                    Ok(Theme::Light) => false,
                    Ok(Theme::System) => window.theme().map_or(true, |t| t == tauri::Theme::Dark),
                    Ok(Theme::Dark) | Err(_) => true,
                };
                let hwnd = window.hwnd()?;
                crate::window::apply_frame_style(hwnd, dark);
                apply_window_icon(&window);
            }
            Ok(())
        })
        .on_page_load(move |webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                // Start the first folder scan after the window opens, on a background thread.
                webview.state::<Arc<AppState>>().scan_library_once();
                // `--screen`: the first page load opens that screen.
                if let Some(screen) = start_screen
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                    && let Err(err) = webview.eval(open_screen_script(screen))
                {
                    tracing::warn!("cannot open the screen {screen:?}: {err}");
                }
            }
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::ScaleFactorChanged { .. } => {
                    if let Some(window) = window.get_webview_window("main") {
                        apply_window_icon(&window);
                    }
                }
                tauri::WindowEvent::Resized(_) => {
                    if window.is_minimized().unwrap_or(false) {
                        window.state::<Arc<AppState>>().window_minimized();
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    let state = window.state::<Arc<AppState>>();
                    if state.close_requested() == CloseAction::Hide {
                        api.prevent_close();
                        if let Err(err) = window.hide() {
                            tracing::warn!("cannot hide the window: {err}");
                        }
                        // The last job can end between the check and the hide.
                        state.window_hidden();
                    }
                }
                tauri::WindowEvent::Focused(true) => {
                    window.state::<Arc<AppState>>().window_focused();
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            crate::commands::get_status,
            crate::commands::set_buffer,
            crate::commands::set_buffer_mode,
            crate::commands::save_now,
            crate::commands::test_hotkey,
            crate::commands::is_first_run,
            crate::commands::complete_first_run,
            crate::commands::list_clips,
            crate::commands::get_clip,
            crate::commands::get_storage_usage,
            crate::commands::set_favorite,
            crate::commands::set_title,
            crate::commands::rename_clip,
            crate::commands::delete_clip,
            crate::commands::undo_delete,
            crate::commands::copy_to_clipboard,
            crate::commands::copy_clip,
            crate::commands::revert_to_original,
            crate::commands::start_drag,
            crate::commands::open_folder,
            crate::commands::highlights_usage,
            crate::commands::keep_clip,
            crate::commands::unkeep_clip,
            crate::commands::touch_clip,
            crate::commands::hold_clip,
            crate::commands::release_clip,
            crate::commands::highlight_games,
            crate::commands::read_config,
            crate::commands::write_config,
            crate::commands::predict_export,
            crate::commands::queue_export,
            crate::commands::export_jobs,
            crate::commands::cancel_export_job,
            crate::commands::clear_finished_exports,
            crate::commands::retry_export_job,
            crate::commands::run_exports_now,
            crate::commands::subtitle_model,
            crate::commands::download_subtitle_model,
            crate::commands::cancel_subtitle_model_download,
            crate::commands::remove_subtitle_model,
            crate::commands::undo_remove_subtitle_model,
            crate::commands::start_subtitles,
            crate::commands::clip_transcript,
            crate::commands::voice_model,
            crate::commands::download_voice_model,
            crate::commands::cancel_voice_model_download,
            crate::commands::remove_voice_model,
            crate::commands::undo_remove_voice_model,
            crate::commands::split_voices,
            crate::commands::edit_speakers,
            crate::commands::list_voices,
            crate::commands::rename_voice,
            crate::commands::remove_voice,
            crate::commands::remove_all_voices,
            crate::commands::undo_remove_voices,
            crate::commands::font_families,
            crate::commands::smooth_available,
            crate::commands::get_clip_edits,
            crate::commands::set_clip_edits,
            crate::commands::track_levels,
            crate::commands::mix_levels,
            crate::commands::decode_track,
            crate::commands::app_info,
            crate::commands::set_frame_theme,
            crate::commands::open_config,
            crate::commands::start_recorder,
            crate::commands::log_folder,
            crate::commands::open_log_folder,
            crate::commands::export_logs,
            crate::commands::play_save_sound,
            crate::commands::running_programs,
            crate::commands::pc_check,
            crate::commands::last_pc_check,
            crate::commands::open_windows_settings,
            crate::commands::scan_games,
            crate::commands::game_programs,
            crate::commands::check_game_folder,
            crate::commands::list_input_devices,
            crate::commands::watch_mic,
            crate::commands::list_gpus,
            crate::commands::pick_folder,
            crate::commands::pick_program,
            crate::commands::check_update,
            crate::commands::install_update,
            crate::commands::cancel_update,
            crate::commands::take_updated,
        ])
        .build(tauri::generate_context!())?;
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            app.state::<Arc<AppState>>().shutdown();
        }
    });
    Ok(())
}

/// The script that opens `screen` in the window.
fn open_screen_script(screen: Screen) -> String {
    format!("location.hash = \"{}\";", screen_hash(screen))
}

/// Brings the window to the front (shows it when a close hid it, restores it when it is
/// minimized) and opens `screen` when it names one. The tray of the recorder gave the right
/// to take the focus (`AllowSetForegroundWindow`).
fn show_window(handle: &tauri::AppHandle, screen: Option<Screen>) {
    let Some(window) = handle.get_webview_window("main") else {
        return;
    };
    for (step, result) in [
        ("show", window.show()),
        ("unminimize", window.unminimize()),
        ("set_focus", window.set_focus()),
    ] {
        if let Err(err) = result {
            tracing::warn!("cannot {step} the window: {err}");
        }
    }
    if let Some(screen) = screen
        && let Err(err) = window.eval(open_screen_script(screen))
    {
        tracing::warn!("cannot open the screen {screen:?}: {err}");
    }
}

/// Give `window` the small and large icon of the icon resource at its DPI
/// ([`crate::window_icon::apply_app_icons`]).
fn apply_window_icon(window: &tauri::WebviewWindow) {
    match window.hwnd() {
        Ok(hwnd) => crate::window_icon::apply_app_icons(hwnd),
        Err(err) => tracing::warn!("cannot set the window icons: {err}"),
    }
}
