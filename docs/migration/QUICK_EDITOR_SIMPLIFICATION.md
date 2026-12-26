# Quick Editor simplification

Assessment and implementation plan for `dev/0.4.0-unified` at `df7dfe4`, 2026-12-10. The owner’s December 10 direction narrows the [December 8 Quick Editor direction](../../HANDOFF.md#2026-12-08-product-direction-owner-quick-editor-not-a-full-video-editor). Open one clip, choose the interval and audio to keep, and save it from the overlay. Studio is a separate window in 0.5.0 or later.

## 1. Product and UX assessment

The [WPF inventory](UI_EDITOR_INVENTORY.md) and [parity matrix](UI_PARITY.md) explain how the gallery and output settings reached Slint. Some missing-feature notes there predate the current implementation. This assessment follows the current source and Opus’s December 10 isolated real-app run. The [UI decision record](UI_DECISION.md) identifies preview geometry and dense timelines as areas to validate across platforms.

### Current controls

| Control today | Disposition | Proposed treatment |
| --- | --- | --- |
| Back to clips, clip name, status/error | Keep | Return to the library. Keep the name and actionable status. |
| Codec, dimensions, FPS and bitrate readout beneath the name | Move to Studio | Use the header space for status and the clip name. |
| Show/Hide clips, G, gallery rows, scrolling, resize drag and double-click reset | Remove | Browse in the library before opening the editor. |
| Previous/Next clip arrows and Page Up/Page Down | Remove | Remove these editor entry points for switching clips. |
| Preview click, Play/Pause and Space, time readout, Left/Right seek | Keep | Preserve the current playback behavior and loading/error cover. |
| Playback speed and Up/Down, mute/unmute, volume slider/percentage and +/− | Keep | Keep these in playback transport. |
| Full screen and F, Exit full screen and Esc, auto-hide bar, fullscreen play/speed/mute and progress line | Keep | Preserve current fullscreen behavior. |
| Start/end handles, thumbnail strip and ruler, click/drag scrubbing, playhead, interval/duration readout | Keep | Preserve fine trim adjustment and the shared time axis. |
| Zoom −/+/Fit, zoom readout, Ctrl+wheel zoom and wheel/horizontal pan | Keep | Preserve navigation on long recordings. |
| Show/Hide audio tracks | Remove | Show the audio section below the timeline. Collapse its groups to reclaim space. |
| Group expand/collapse and checkboxes, group details, per-track checkboxes, waveform rows and lane scrolling | Simplify | One hierarchy with group-level export inclusion, track-level export inclusion and a waveform per physical track. |
| Header Audio button, popup explainer and duplicate group/track controls, including flat fallback | Remove | Use the inline section for both browsing and inclusion. |
| As recorded, Grouped tracks, Individual tracks, Merge to one track and output-count text | Simplify | Show **Separate tracks** and **One track**, with the resulting count. Grouped output moves to Studio. |
| Master, group and per-track gain −/+, dB readouts and audio Reset | Move to Studio | Quick Editor exports at unity gain. |
| Clipping advisory and Prevent clipping switch | Simplify | Apply peak protection automatically when summing two or more tracks. |
| Replace-removes-sources checkbox in Audio | Simplify | Explain the audio change in the Replace confirmation. |
| Output button and Output Reset | Remove | Retire the popup. |
| Output video codec, audio codec, resolution and kbps fields | Move to Studio | FPS belongs there too. The current popup has no FPS picker. |
| Precise cut switch | Remove | Choose the cut path automatically. |
| Output Merge audio checkbox | Remove | Use the single **One track** choice in the audio section. |
| Save changes…, Save as new video, Replace original…, Cancel/dismiss, free-space warning and recovery shortcut | Simplify | One-click **Save a copy**. Keep **Replace original…** as a secondary action with confirmation and recovery. |
| Export progress and Cancel, unsaved-change discard confirmation | Keep | Keep job cancellation, safe navigation and clear failure feedback. |
| Show/Hide markers and P, right-panel resize/reset, marker diamonds/row seek, previous/next markers and [ / ], Add at playhead and M, rename/accept and F2/R, delete and Del/Backspace, Export markers, chapter count | Keep | Retain the collapsed-by-default recording tools from December 8. Keep marker controls conditional on recording or existing chapters. |
| Previous-version cards, Manage versions…, Recovery Close/dismiss, preview selection, Restore, Save a copy, Delete, type EMPTY and Empty | Keep | Retain recovery for existing versions and replacements. Label the panel toggle for its actual contents when it only has versions. |

Control sources include the [editor page](../../apps/shadowless-app/ui/pages/editor.slint), [editor widgets](../../apps/shadowless-app/ui/editor), [shell dialogs](../../apps/shadowless-app/ui/main.slint) and [recovery panel](../../apps/shadowless-app/ui/recovery/recovery-panel.slint).

### Observed problems

Evidence files are in `~/.local/share/dev-artifacts/shadowless/physical-test-db42667/runs/20261210-192625-GlCqHNlu/verify/` under `shots/`, with export measurements in `REPORT.md`. The run used a private headless sway and copied E2E clips with the mock capture backend. It supplies Linux app evidence for this build.

- **Clip switching competes with the edit.** `04-editor.png` shows a gallery toggle and two clip arrows even with the gallery closed. The page can also open the gallery automatically at 1400 px, taking space from the preview. Library navigation already supplies the clip picker. [Gallery and transport bindings](../../apps/shadowless-app/ui/pages/editor.slint#L103)
- **The audio section looks cropped.** `wave2.png` shows the group immediately after PC peeking below the viewport. `mic2.png` shows the Microphone waveform and groups packed against the lower edge. Both show clipped track labels at the waveform gutter. The dock has 6 px padding, a fixed 150 px label gutter and a height cap calculated in 28 px units even though group headers are 26 px. [Dock and lanes](../../apps/shadowless-app/ui/pages/editor.slint#L326)
- **Audio is split across two places.** `04-editor.png` shows **Audio** and **Show audio tracks**. In `05-export-layouts.png` the popup covers the preview and part of the timeline while repeating the groups seen below. It asks users to interpret two similar separate-track modes and links Replace confirmation to a checkbox inside Audio. Layered modes also use different group mute state from the physical track selection, which makes the two surfaces harder to reason about. [Audio popup](../../apps/shadowless-app/ui/pages/editor.slint#L459), [row actions and export assembly](../../apps/shadowless-app/src/main.rs#L1259)
- **Output exposes technical decisions and a duplicate merge control.** `out.png` shows three closed dropdowns reading **0**. The editor passes numeric IDs as strings and `DarkCombo` displays `current` on its closed face. The legacy merge checkbox applies in Streams mode, while the recorded-map popup also has a separate SingleMix mode. [Output controls](../../apps/shadowless-app/ui/pages/editor.slint#L544), [DarkCombo](../../apps/shadowless-app/ui/settings-controls.slint#L128), [export options](../../apps/shadowless-app/src/main.rs#L1427)
- **Exactness and preservation differ today.** Opus’s fast export of a 1.9–9.9 s selection with a 2 s GOP produced 0–10 s. The screenshot’s Precise cut switch is on for that capture of the menu, while the page initializes it off. Precise mode re-encodes the video and selected audio, and an unset codec can yield H.264/AAC outside WebM. The Audio popup’s blanket promise that video is copied can therefore be wrong. [Default](../../apps/shadowless-app/ui/main.slint#L174), [export mode and encoding](../../crates/media/src/lib.rs#L600)

## 2. Proposed simplified interaction model

### Layout and defaults

1. **Header and player.** Back, filename, **Save a copy**, and secondary **Replace original…**. Keep transport immediately below the video. Keep the conditional Markers/Versions affordance closed initially. The current preview rectangle contract continues to place the video as the layout changes.
2. **Timeline.** Default to the full clip and Fit zoom. Keep visible start, end and duration. Use one horizontal axis for the thumbnail strip and every expanded waveform, including when zoomed or panned.
3. **Audio for export.** Put the heading, layout choice and resulting track count just below the timeline. Put collapsible group rows and their tracks below that. Use a divider and clear header-to-list spacing, a bottom inset, and an internal scroll area whose height accounts for full rows. Preserve preview space at small window sizes. Use an elided label with a full tooltip/accessibility name and a shared gutter so the waveform axis stays aligned. Keep group expansion and export inclusion as distinct focusable controls.

All groups and tracks start included. Groups start collapsed. Each header shows its included/total track count. A group switch gates its tracks as a unit and remembers individual selections while off. Re-enabling restores those selections. Dim children while the group is off and keep expand/collapse available for browsing. A track already mixed at capture is one checkbox and one waveform, with a short **Shared track** label and the recorded source names available on inspection.

Use the inline section as the single place to control export audio. Keep the area near the player for transport. If the audio list is taller than the viewport, keep the layout choice and count visible above the scrolling rows. Playback listening controls stay owned by volbug. Label export inclusion clearly and coordinate any existing coupling with that workstream.

### Audio layout and gain

| Existing layout | Quick Editor behavior |
| --- | --- |
| **As recorded** (`Streams`) | Rename to **Separate tracks** and make it the default. Keep one output track per included physical track in source order. With everything selected, the track layout is as recorded, including tracks that were mixed at capture. “As recorded” describes the layout, so it needs no separate button and makes no promise about encoded bytes. |
| **Individual tracks** | Fold its user-facing outcome into **Separate tracks**. Preserve the distinct layered render mode in Core for Studio. |
| **Grouped tracks** | Move one-output-track-per-group rendering to Studio. Quick Editor groups are for browsing and inclusion. |
| **Merge to one track** and **Merge audio** | Combine into **One track**. Mix all effective selections together to one output track. |

Show the layout choice when the source has two or more physical tracks. Keep an explicit **No audio in export** count when everything is excluded. If **One track** is selected with one included stream, pass through that stream using the same cut policy as Separate tracks. With zero included streams, save video only. A source with one stream still has its inclusion control and waveform. A source with zero streams shows **This clip has no audio tracks**.

Remove export master, group and per-track gain from Quick Editor. Separate tracks retain their recorded levels. Remove the **Prevent clipping** switch and apply a limiter after the sum for two or more tracks, without auto makeup gain. A brief hint under **One track** can explain that loud combined peaks are reduced. Leave uncombined audio unfiltered. Keep gain and limiter controls supported by Core for Studio.

Without a recorded map, keep the existing title-based Game, Chat, Music, Microphone and PC buckets (PC when unsure), with **Groups inferred from track names**. The same two export layouts work by physical stream selection. Retain the flat waveform row for a single ungrouped track and retain usable track names or numbered labels. Use recorded metadata wherever it exists. Display guesses never become recorded routing metadata or imply that any shared sources can be split.

### Trim and save

- **Typical flow.** Starting with a clip open, drag the start, drag the end, then click **Save a copy**. That is three interactions, or four including opening from the library. An edge-only trim takes two interactions from the editor. The common path needs no audio settings or save dialog. Keep progress, Cancel, error/low-space handling and the original clip. Show the selected duration and output audio count before saving.
- **Replacement.** The secondary **Replace original…** opens the existing space-aware confirmation and recovery flow. State when kept tracks will be mixed or source audio will be removed, and confirm that exact clip revision and export selection. A changed plan requires fresh confirmation. Retain atomic replacement and restore.
- **Cut policy.** Hide the fast/precise choice. Copy the recorded video packets when the intended boundary can be met at source frame/packet precision with valid A/V timing. For 0.4.0, ship a conservative full-range copy path and use precise encoding for arbitrary trims. Add more copy cases only when both edges are verified safe for the output. A 1.9 s start must stay near 1.9 s at source frame precision. The export may take longer to achieve it.
- **Quality on precise cuts.** Keep the source codec, dimensions, frame cadence and compatible pixel/color properties, with a high-quality source-derived encode policy and no downscaling or user-entered bitrate cap. Re-encoding can change the bytes and size. Tell users briefly when an export needs processing and show progress. Preserve selected audio codecs for independently encoded streams where supported. If the required preserving encode is unavailable, give a save error with the original intact. Never silently snap a requested interval or substitute a lower preset. Boundary-only re-encoding is a later optimization.

## 3. Technical impact and phased handoff

### UI and export boundaries

- **Presentation.** `ui/pages/editor.slint`, `ui/editor/{transport,lanes,timeline,save-dialog}.slint` and editor wiring in `ui/main.slint` own the rearranged controls, focus and shortcuts. Remove editor-specific gallery bindings and requests after their last caller. Keep chooser and thumbnail behavior in the library. Obsolete gallery preferences can be ignored on read with no settings migration. Keep yielding the absolute preview rectangle and keep fullscreen behavior. Coordinate shared-file edits with volbug and leave the player, decoder and playback mix implementation to that worker.
- **App export state.** In `editor_audio.rs` and the editor portions of `main.rs`, derive both the count and request from the same physical tracks after applying group gates. Retain the probe’s actual stream index for the wire (row position and layout audio ordinal are different IDs). Send `None` for all, `Some([])` for none, or the ordered selected indices. Use `AudioExportMode::Streams` for both layouts and set `merge_audio` only for One track with at least two inputs. This uses one path for recorded and inferred groups. Core already remaps recorded layout ordinals for subsets and writes the Mix layout from real metadata when it exists. See [client serialization](../../crates/client/src/lib.rs#L556) and [layout selection](../../crates/media/src/audio_export.rs#L463).
- **Save state.** Update the dirty snapshot, untouched baseline, summary and replacement confirmation to use the effective request. Include latent per-track choices if retained while a group is off, and keep view/expansion state out of dirty tracking. The confirm signature should use clip revision, interval, effective stream IDs and layout. Keep `submit_export` job IDs and queue/failure handling intact. Direct save must handle low space without asking for the Replace-specific capacity check.
- **Media changes required.** `crates/media/src/lib.rs` currently uses explicit Fast/Precise modes and output codec defaults. Implement automatic selection as an opt-in Quick Editor policy through the client and Core trim parser if a wire change is needed, with existing flags retaining their behavior. Resolve source-preserving encode settings at the media probe so the app needs no second encoder policy. In `crates/media/src/audio_export.rs`, add an opt-in post-sum limiter on the Streams merge path. The current legacy `limiter` flag attaches to nonzero input gain filters and does not protect the unity-gain sum. Preserve existing limiter semantics for other callers. Keep chapter retiming, timestamps, layout verification and staging on either cut path. [Current API guide](CORE_EDITOR_API.md), [media export](../../crates/media/src/lib.rs#L549), [legacy mix](../../crates/media/src/audio_export.rs#L379)
- **Keep for Studio and existing clients.** Keep explicit Fast/Precise, codec/height/bitrate overrides, `amode=grouped|individual|mix`, the existing merge path, group/source selection and gains, master/per-track gain, limiter, and `confirm-audio`. Keep `trim`/`export`, Replace/Overwrite, waveform and probe, progress/cancel, recovery and chapter APIs compatible. A distinct Studio UI can expose the technical options and add FPS when needed. The Core currently has no trim FPS override.

### Verification and translation risks

- **Selection and publication.** Test all/some/none, 0/1/many input tracks, sparse stream indices, partial selections through group off/on and layout switching, a recorded shared track and a legacy clip without a map. Verify counts, order, dropped audio and layout tag round trips. Verify that Replace with an audio-changing plan goes through its confirmation, that cancellation and low space leave the original safe, and that Save does not clear edits made after submission.
- **Cut and mix.** Use the existing FFmpeg fixtures in `crates/media/tests/{ffmpeg,editor_export,chapters_recovery}.rs`. Add a 2 s GOP fixture with the 1.9–9.9 s selection and verify content edges and sync, including audio-only edits and full-range copies. Compare video packets on copy and codec, dimensions, frame cadence and supported color metadata on precise saves. Test overlapping loud inputs for clipping and a one-track selection for unchanged levels. Check chapter retiming, recovery and absence of leftover staging files on failure or cancellation. Cover H.264, HEVC and supported WebM plus a failed preserving-encode case.
- **UI and locales.** Check waveform alignment while zoomed, collapsing while scrolled, a clipped final row, long labels, keyboard focus/Esc and save clicks at small and wide sizes. Verify the preview and fullscreen rectangle across the layout change and coordinate listening checks with volbug. Add Slint `@tr` messages and update bundled `apps/shadowless-app/i18n/*/LC_MESSAGES/shadowless-app.po`. Route Rust-generated counts, inferred/shared labels and saving feedback through localizable messages with placeholders and plural handling. Keep shared widget strings used elsewhere. Smoke test English and a longer translated locale. Run on Windows 10/11 and Arch/CachyOS with the unified app as available, recording compile evidence and runtime evidence separately.

### Ranked tasks

| Rank | Release and size | Handoff and acceptance |
| --- | --- | --- |
| 1 | 0.4.0, medium, 1–2 days | Define the app’s export plan from physical IDs and group gates. Wire Separate/One track and shared counts through `editor_audio.rs` and `main.rs`. Pin the selection matrix in app tests, including inferred groups, zero or one selected track, dirty state and replacement signature. |
| 2 | 0.4.0, medium/large, 2–4 days | Implement the opt-in automatic cut and protected sum in client/Core/media. Prove copy preservation, the off-keyframe regression and A/V sync, same-codec precise export and post-sum peak behavior. Keep the existing parser/FFmpeg fixtures passing. Land before exposing the simplified save path. |
| 3 | 0.4.0, medium, 1–2 days | Remove gallery/navigation and the Audio and Output popups. Build the inline dock with existing lanes, keep the video rectangle, wire direct Save a copy and the secondary Replace confirmation. Verify three actions from an open clip, with geometry and audio mix ownership coordinated with volbug. |
| 4 | 0.4.0, small/medium, 1–2 days | Complete translations, run `cargo test -p shadowless-app -p shadowless-client -p shadowless-core-proto -p shadowless-media` with FFmpeg available, then repeat the saved-artifact checks in an isolated app run. Update parity evidence when that work lands. |
| 5 | 0.5.0+, large, separate project | Design the Studio window around existing Core/media. Bring back technical options, grouped/individual rendering and audio gain controls there. Scope and size the Studio UI separately. |

0.4.0 estimate is 5–10 engineering days including validation, with the supported-codec handling and cross-platform testing carrying the most uncertainty. The layout pass alone is smaller. Retiring Output before the new cut policy is ready would hide the escape hatch people currently need for off-keyframe cuts.
