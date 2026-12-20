# WP-GP7: the editor in GPUI: the tab `Export`, `Keep` and `Copy`

Lane: Opus 5.5, thinking high (omp). Depends on: the base of the GPUI app (merged). Beside you: WP-GP6 builds the layout, the player and the timeline of the same screen, and WP-GP8 the subtitles, each in its own files.

## Goal

`docs/workplan/GPUI-SCREENS.md` has the rules of each screen package. You build what makes a clip fit Discord, the reason for fn8: "a rust clipping software that aims to create clips under 50mb for easy sharing on discord". The tab `Export` of the right panel shows the targets and the size that fn8 predicts, and it saves. The header gets `Keep` and `Copy`.

The owner decided how the versions of a clip work (2026-12-06): one card for a clip is its original (never changed) and at most 1 edited version. `Save` renders into the clip and does NOT copy. `Save as new` makes a separate clip. `Original` deletes the render and keeps the edits. `Quick cut` is a visible button with no key. Ctrl+C on unsaved edits queues a Save with a copy. The words on the screen are `Save`, `Save as new`, `Original`, `Saved`, `Source`, `Quick cut`, `New`, `Copy queued`.

## Sources

- `ui/src/lib/screens/Editor.svelte` (read all of it; your parts are the script logic of the target, the prediction, `saveState`, `copiesFor`, Save, Save as new, Quick cut, Original, Keep, Copy and the jobs that they follow, and the markup of the tab `Export` and of `Keep` and `Copy` in the header), `ui/src/lib/components/SizeBadge.svelte`.
- `design/v2/spec.md`: sections 6 (the export panel), 15 (the resolution, `Advanced`, the custom limits, the bitrate and the quality floor, the GPU, the export queue as far as the panel starts jobs), 16 (the clip versions: read all of it), 20 (`Keep` of a clip of the list Highlights).
- Mockups: `design/v2/screens/export-*.html` and the editor mockups that show the panel.
- Logic: `fn8_view::{budget, versions, exports, format, edits}`, `fn8_ui::predict_export_budget` and the export types of `fn8-ui`.
- The rules of the web checks: `ui/scripts/versions-check.ts` and the rules `versions` of `design-check.ts`.
- `GPUI-KIT.md` section 3: the slots, the shared state, and the rules 4 (store now before a backend call) and 7 (`Keep` moves the clip).

## Your files

`crates/fn8-app/src/screens/editor/panel.rs`, `screens/editor/save.rs`, `crates/fn8-app/tests/screens/editor_export.rs`.

## What to build

1. The targets: the list with the predicted size and its state for each (fits, over the limit, by symbol and fill, never by hue), the selected target in the state, the keys 1 to 4 as orders from WP-GP6.
2. Custom: the limit in MB (`kit::number`, its maximum follows `Advanced`: `set_spec`), and with `Advanced` on the modes of the spec (limit, bitrate, quality) with their fields.
3. The size meter with the hatch for the part over the limit (`kit::hatch`), the info bars of the panel (`No AV1`, copy needs a new encode, and the others of the Svelte panel), `Smooth` with its state.
4. `Save` with its states and its meter, `Save as new`, `Quick cut` (it tells the state that it has the pointer or the focus, so the timeline shows its range), `Original`. Each stores the edits first (`state.flush`), then queues its job, then follows the job: the snackbars, `Saved`, `Copy queued`, the claimed jobs.
5. The prediction: 1 call for the selected target after a change of the edits (not for each frame of a drag: the rule of the Svelte panel), written to the state with `already_fits`, so `Copy` reads it.
6. `Keep` and `Copy` in the header (`save.rs`): `Copy` by the rules `saveState` and `copiesFor` (a clip that fits is copied as it is; unsaved edits queue a Save with a copy); `Keep` for a clip of the list Highlights, with the move of the clip to its new path (`state.moved`).
7. The orders of the keys: `Save`, `SaveAsNew`, `Copy`, `Keep`, `Target(i)`.

## Acceptance (beside `GPUI-SCREENS.md` section 5)

1. `Save` does not copy; Ctrl+C on unsaved edits queues 1 Save with a copy; a clip that already fits is copied with no job. Each compared with `fn8_view::versions`.
2. `Keep` on a listed clip of the mock (`MockBackend::add_listed_clip`): the next store and the next Save use the new path.
3. Each backend call of yours comes after the stored edits (a test with a change that waits for its store).
4. The maximum of the limit field follows `Advanced` while the panel stays open.
5. A drag of a trim of 40 steps gives few predictions (state the rule and its count), and the size shown never goes back to an older value.
6. Pictures: the panel with a target that fits and one over the limit, Custom with `Advanced` off and on, Save in each of its states, a clip with an edited version (`Original` on), the header with `Keep` and `Copy`.

## Not your work

The layout of the editor and the tabs (WP-GP6). The queue popup (WP-GP13). The export engine.
