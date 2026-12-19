//! The API with no Tauri (WP-GP2): [`AppState`] on the [`MockBackend`] runs export jobs, and
//! its events and the close rule reach the shell of the window as [`AppEvent`]s. These tests
//! also run without the feature `webview`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fn8_types::edit::ClipEdits;
use fn8_ui::{
    AppEvent, AppState, CloseAction, ExportOutput, ExportRequest, ExportState, ExportTarget,
    MockBackend, QueuedExport, UiEvent,
};

/// The app on a new mock backend, and the events that its shell got.
fn app() -> (Arc<AppState>, Arc<Mutex<Vec<AppEvent>>>) {
    let app = AppState::new(Arc::new(MockBackend::new()), None);
    let events = Arc::new(Mutex::new(Vec::new()));
    let shell = Arc::clone(&events);
    assert!(app.connect(Arc::new(move |event| shell.lock().unwrap().push(event))));
    (app, events)
}

/// A `Save as new` of the first sample clip, with no copy to the clipboard.
fn request(app: &AppState) -> ExportRequest {
    let clip = app.list_clips(None).unwrap().remove(0);
    ExportRequest {
        clip_path: clip.path.clone(),
        edits: ClipEdits::new(clip.duration_ms),
        target: ExportTarget::Fit20Mb,
        copy_to_clipboard: false,
        keyframe_copy: false,
        output: ExportOutput::SaveAsNew,
    }
}

/// Waits until the job `id` is finished, at most 10 s.
fn wait_finished(app: &AppState, id: u64) -> QueuedExport {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let job = app.export_jobs().into_iter().find(|job| job.id == id);
        if let Some(job) = job.filter(|job| job.state.is_finished()) {
            return job;
        }
        assert!(Instant::now() < deadline, "the job {id} did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The states of the job `id` in the `Exports` events of `events`, in their order.
fn job_states(events: &[AppEvent], id: u64) -> Vec<ExportState> {
    events
        .iter()
        .filter_map(|event| match event {
            AppEvent::Ui(UiEvent::Exports { jobs }) => jobs.iter().find(|job| job.id == id),
            _ => None,
        })
        .map(|job| job.state.clone())
        .collect()
}

#[test]
fn the_api_runs_one_export_job_and_the_shell_gets_its_exports_events() {
    let (app, events) = app();
    // The mock records a game: with `Wait for game` the job would wait.
    let mut config = app.read_config().unwrap();
    config.ui.wait_for_game = false;
    app.write_config(&config).unwrap();

    let id = app.queue_export(request(&app)).unwrap();
    let job = wait_finished(&app, id);
    assert!(
        matches!(job.state, ExportState::Done { .. }),
        "the job ended as {:?}",
        job.state
    );

    // The last `Exports` event can come just after the state changed.
    let deadline = Instant::now() + Duration::from_secs(5);
    let states = loop {
        let states = job_states(&events.lock().unwrap(), id);
        if states.last().is_some_and(ExportState::is_finished) {
            break states;
        }
        assert!(
            Instant::now() < deadline,
            "no event with the end of the job: {states:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    // The first event can show the job as queued or as running already: the worker is fast.
    assert_eq!(states.last(), Some(&job.state));
    // With the window open, the end of the job is no order to the shell.
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .all(|event| matches!(event, AppEvent::Ui(_))),
        "the shell got an order"
    );
    app.shutdown();
}

#[test]
fn a_close_with_a_waiting_job_hides_the_window_and_the_app_exits_after_the_job() {
    let (app, events) = app();
    // `Wait for game` is on and the mock records a game: the job waits.
    let id = app.queue_export(request(&app)).unwrap();
    assert_eq!(app.close_requested(), CloseAction::Hide);
    // The shell keeps the window, hides it and tells the app. The job still waits: no exit.
    app.window_hidden();
    assert!(
        !events
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, AppEvent::Exit)),
        "the app exited while a job waits"
    );

    app.run_exports_now();
    wait_finished(&app, id);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !events
        .lock()
        .unwrap()
        .iter()
        .any(|event| matches!(event, AppEvent::Exit))
    {
        assert!(
            Instant::now() < deadline,
            "the app did not exit after the last job"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // With no job left, a close exits at once.
    assert_eq!(app.close_requested(), CloseAction::Exit);
    app.shutdown();
}
