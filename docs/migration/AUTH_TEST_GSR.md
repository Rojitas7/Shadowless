# Owner-authorised GSR replay test

Status: **prepared, awaiting an owner-authorised run**.

This smoke test uses the Rust `GsrBackend` portal entry point on the owner's
Linux Wayland desktop. It runs a video-only, 10-second replay buffer, requests
one save over the adapter's private Unix socket, and checks normal shutdown.
The fixture supplies the token handoff file directly. The Core CLI currently
serves a mock backend. Core IPC, token-store adoption, restore across restarts,
audio, and other capture sources are outside this run's scope.

## Before the run

- [ ] Get explicit desktop-owner authorisation for this capture, including the
  source to share and where the test clip may be kept. Run from a terminal in
  the owner's Wayland session as the desktop user. The portal may retain a
  grant in its permission store after the temporary token file is removed.
- [ ] Prepare a non-sensitive window or output with visible motion, such as a
  timer. Select only that source in the portal picker. Cancel if the picker
  offers only a source containing private material.
- [ ] Use an existing native GPU Screen Recorder executable with `-ipc` and
  `-portal-session-token-filepath` support, a working H.264 GPU encoder, a Rust
  toolchain, and `ffprobe` on PATH. Record the GSR build, compositor and portal
  backend versions. Abort on any request for privileges. Keep the existing
  Shadowless and desktop services running. If capture is busy or the test
  interferes with a live session, cancel and record the blocker.

## Run once

From the repository root, substitute the absolute path to the intended GSR
binary. The flag attests to authorisation already given by the owner.

```bash
RUSTUP_TOOLCHAIN=stable bash crates/gsr-adapter/tests/run_real_gsr.sh \
  --owner-authorised /absolute/path/to/gpu-screen-recorder
```

- [ ] Approve the prepared source in the picker. Record the number of picker
  prompts. The fixture starts with a fresh, empty `0600` token file in its
  printed `0700` run directory under `/tmp`. Never copy the token contents into
  logs or reports.
- [ ] After GSR answers the readiness probe, leave the test source visible for
  the 13-second warm-up. The fixture then sends one save and stops the recorder.
  Let it report a failure on timeout, denial, or save error. A timed-out save
  may have written a clip. Record the result before considering another run.
- [ ] Confirm the fixture passes. It expects exactly one `ClipSaved` event, a
  clean exit, a nonempty private token file before cleanup, and an MP4 that
  `ffprobe` can decode without errors. It reports the clip path, decoded frame
  count and duration. The allowed duration is 8–13 seconds to account for
  keyframe alignment around the configured 10-second target.
- [ ] Play the clip and confirm it shows only the approved source with visible
  motion. Verify the fixture's sharing indicator cleared, the live application
  is still responsive, and the token file is gone. The runner removes the
  token on shell exit and leaves the private clip directory for review. If the
  runner was forcibly killed, check that its recorder has exited and remove its
  leftover token from the printed directory.

Record the date, Git ref, environment versions, picker count, startup/save/stop
outcomes, duration, frame count, and playback result. Retain or delete the
private run directory according to the owner's authorisation.

See the [GSR control research](research/GSR_CONTROL.md) for IPC and replay
semantics, and the [isolated portal lab results](research/PORTAL_RESTORE_RESULTS.md)
for the prior token-handling evidence.
