# 0.5.0 modularity: early read-only assessment (2026-12-11)

No design or implementation. Scope: whether the 0.4 architecture can carry optional Studio, language packs, themes,
optional components and a light base install, and the cheapest route for each (Ponytail: reuse what exists, add a
mechanism only when a real need appears). Skills used: ponytail (scope and simplicity), ui-ux-pro-max (theme tokens
and accessibility: semantic tokens, 4.5:1 contrast, never color alone). emil-design-eng was not needed because
nothing here concerns motion.

## What exists today

- **Process split.** Core (IPC server, capture, recovery), the app (Slint, libmpv), the overlay (a separate
  layer-shell binary) and the engine (a separate GPL process). Each talks only over IPC or the command line, and Core
  already negotiates **capabilities** (`caps`). This is the main enabler: optional parts can be optional processes.
- **Themes.** `apps/shadowless-app/ui/theme.slint` has a `Theme` global with semantic aliases (`surface-*`, `state-*`,
  radius and space tokens), commented "0.5.0 theming swaps these". About 40 raw hex colors remain outside it, mostly in
  the player, editor, transport and popups.
- **Languages.** There are 11 languages, compiled in with `slint_build … with_bundled_translations("i18n")` (468 KB of
  sources) and selected at runtime with `select_bundled_translation`. Rust messages map through `i18n.rs`.
- **Size.** The base AppImage is 112 MB compressed and 312 MB unpacked. 226 MB of that is the libmpv and FFmpeg
  closure (APPIMAGE_ASSESSMENT_040).

## Per goal

| goal | fits the architecture? | cheapest route | prerequisite / risk |
|---|---|---|---|
| **Optional Shadowless Studio** | yes | A separate binary, like the overlay: a Studio process that speaks Core IPC and the media crate. The base keeps the frozen Quick Editor. The launcher only looks for the Studio binary at a fixed path, and the app shows a "Studio" entry when Core reports it. | Studio needs the same FFmpeg, so it must share the bundle's libs: ship it inside the same AppImage or as a second package that depends on the base. Plan the IPC surface (export jobs, project files) first. |
| **Optional language packs** | already solved for shipped languages | **Keep all languages bundled.** They cost well under 1 MB, so packs would save nothing. Add a runtime-loaded path (gettext catalogues from a data directory) only when community languages are accepted without a release. | Runtime catalogues need validation (format placeholders) and a fallback to English. That is not needed for 0.5.0 unless the owner wants outside contributions. |
| **Themes and customization** | yes, mostly prepared | (1) Move the ~40 raw colors into `Theme` (mechanical; Codex-suitable). (2) Make the palette properties `in-out` and set them at startup from a small key=value theme file in the UI config folder, the same format as `core-settings`; no new dependency. (3) Ship 2–3 built-in themes; a user file only overrides tokens. | Validate every user theme at load (text/surface contrast ≥ 4.5:1; status never by color alone) and fall back to the default. Swap themes instantly without a global animation. Accent-only customization (already in 0.3: `icon=rose`) covers most demand. |
| **Optional components and resources** | partly | Keep them as separate files already resolved at runtime: game catalogue, input-overlay helper, icons. Make "optional" mean *separate package*, not *download on demand*. | Runtime download needs the updater path, which stays disabled until B8 U2/U4/U5 (signed manifests and so on) are done. Do not introduce a second download channel. |
| **Lightweight base installation** | only with build work | The weight is libmpv and FFmpeg, not Shadowless code. Real savings come from a minimal FFmpeg and libmpv build (0.4.1 plan 5.4, est. 100–150 MB unpacked). On Arch an AUR/native package using host mpv/ffmpeg is the lightest base. | A codec and playback coverage matrix is needed before trimming FFmpeg. Splitting the base into modules saves little while both the app and the engine need FFmpeg. |

## Recommendation

For 0.5.0, do in order:
1. Theme token completion and validation (small).
2. The Studio as a separate process with an IPC contract.
3. The minimal FFmpeg/libmpv build if base size matters.

Defer runtime language packs and downloadable components until there is a concrete need and a signed update channel.
None of this requires changing 0.4.0.
