# ADR 0007: One trunk now; shared core and UI framework gated by prototypes

Status: proposed (draft, awaiting owner approval)

## Decision

1. Move to a single `main` and one version/roadmap/ledger. This is a repository decision and is reversible: history and old branches are kept.
2. Rust core, CXX-Qt, Qt Quick/QML vs Slint, libobs-rs, SQLite and an IPC design are **candidates**, not commitments. Each needs a small prototype with measured results (RAM/PSS, CPU idle, startup, binary size, build/packaging cost) recorded in an ADR before adoption.
3. libobs stays the Windows backend and GSR the Linux backend. Neither is rewritten. The backend interface exposes capabilities, typed errors, states and async events and does not force identical internals.
4. Existing implementations stay until their replacement demonstrates parity (see `FEATURE_MATRIX.md`).

## Why

The two lines share no code today (C#/WPF + libobs vs C++/Qt + GSR), so unification means choosing a shared layer. Choosing it from preference would risk a rewrite with no measured benefit; the owner asked to avoid a needless rewrite.

## Alternatives

- Qt/C++ core with a platform backend interface (no Rust): lowest migration cost, reuses 17.5k Linux lines; must be compared in Phase 1.
- Tauri: heavier runtime; secondary candidate.
- Keep two repos with shared data: rejected by the owner.

## Exit criteria for Phase 1

A prototype that starts a mock backend from a headless core, survives UI close, saves a clip event over IPC, and reports idle RAM/CPU against the targets in the 0.4.0 brief; otherwise this ADR is amended to keep the C++ core.
