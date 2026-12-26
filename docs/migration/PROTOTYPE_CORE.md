# Prototype: headless core + mock backend + local IPC (ADR 0007 exit criteria)

Code: `prototypes/core/` (std-only Rust 1.99.1, zero dependencies, offline build). Run: `RUSTUP_TOOLCHAIN=stable cargo test --offline`.

## What it demonstrates (verified)

| Criterion | Result | Evidence |
| --- | --- | --- |
| Core outlives the UI | A client subscribes and disappears without unsubscribing; replay and `save` continue; a second client still receives the event | `tests/lifecycle.rs` passes |
| Save-clip event over IPC | `save` -> `event clip <path>` pushed to subscribers | same test |
| Typed errors | `save` before `start` returns `err NotRunning`, no panic | same test |
| Capabilities | `caps` -> `per_app_audio=true tracks=Some(6) game=false` (mock values) | same test |
| No polling | 3 threads, all blocked on channels/accept; 0 CPU ticks over 10 s idle (`/proc/<pid>/stat`, CLK_TCK=100) | measured once, this machine |
| Footprint | release binary 370 KB; VmRSS 2568 kB, RssAnon 180 kB while idle with replay "running" | measured once |
| Socket hygiene | socket created 0600, removed on `quit` | `src/lib.rs` |

## What it does NOT show

- Nothing about libobs or GSR: the backend is a mock, so the 2.5 MB is a floor for a core with *no engine, no library, no SQLite, no UI bridge*. The brief's 10-30 MB target covers real components; it still has to be measured with them.
- No Qt/Slint, no CXX-Qt, no libobs-rs: not installed, not evaluated here. Rust being viable for a headless daemon says nothing about the UI choice or the engine bindings.
- Single request/response protocol over lines; not a security review (no peer-credential check yet; add `SO_PEERCRED` before a real one). A real protocol needs versioning and framing.
- One run on one machine; no repeated trials.

## Reading for the decision

The "Rust core outlives the UI, event-driven, tiny idle cost" premise is feasible and cheap. The same shape is equally achievable in C++ (a Qt-free daemon), so this prototype alone does not justify Rust; the deciding factors remain engine bindings (Phase 1 libobs/GSR spikes) and UI framework cost.
