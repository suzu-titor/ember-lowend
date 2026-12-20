# Development handoff · 2026-12-20

**Paused during M1. The library is testable. There is no runnable Ember CLI yet.**

The main branch contains the complete public checkpoint. No local worktree or unpublished patch is needed. Read the [engineering specification](../Ember%20Engineering/EMBER_ENGINEERING.md), especially sections 6–8, before resuming implementation.

## Start on a new machine

Install current stable Rust with Cargo, Clippy, rustfmt and the platform linker. On Windows with the MSVC toolchain, use the Visual Studio C++ build tools and Windows SDK.

```sh
git clone https://github.com/suzu-titor/ember-lowend.git
cd ember-lowend
git log -1 --oneline
cargo test --locked --lib
cargo clippy --locked --lib -- -D warnings
```

Expect 42 library tests. The previous Windows x64 environment lacked the default MSVC linker. With the stable Windows GNU LLVM Rust toolchain already installed, these session-only PowerShell settings worked before the Cargo commands above.

```powershell
$env:Path = "$HOME\.cargo\bin;$env:Path"
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnullvm"
$env:RUSTFLAGS = "-C linker=rust-lld -C linker-flavor=ld.lld -C link-self-contained=yes"
```

## What is saved

| Area | State |
| --- | --- |
| [Library](../src/lib.rs) and [diagnostics](../src/doctor.rs) | Versioned manifest and read-only Windows CIM queries. Verify the diagnostic report through the CLI once wired. |
| [Trace parser](../src/trace.rs) and [metrics](../src/metrics.rs) | Legacy PresentMon CSV, explicit PID and swap chain, exclusions, dropped presents, pacing and budget metrics. 42 Windows tests passed. Library Clippy passed with warnings denied. |
| [Report code](../src/report.rs) | Draft manifest validation, no-overwrite saves and descriptive comparisons. Compiled with the library. End-to-end validation remains pending. |
| [Fixtures](../tests/fixtures/) | Synthetic CSVs, manifests and example help text. The stock vector should yield 32.5733 average FPS, 30 ms P99, 10 FPS 1% low and a short-trace warning. |
| [CLI draft](../drafts/main.rs) | Preserved outside Cargo's build targets. It references missing adapter and lab modules. Moving it directly to src/main.rs will break the build. |
| [CI draft](../drafts/check.yml) | Inactive Windows and Linux workflow. Restore to .github/workflows/check.yml when ready to run the full checks. |

No adapter or geometry implementation was saved in the separate checkouts. The trace and metrics sources were identical to the committed versions. The earlier release build covered only the initial library. Full CLI, Linux CI and live game verification remain pending.

## Resume in this order

1. **Finish the M1 offline path.** Integrate only implemented commands from the CLI draft into src/main.rs. Start with doctor, import and compare. Defer the missing adapter and lab calls. Test both fixture imports into a fresh directory, stable signed differences, incompatible contexts, declared resolution changes, synthetic labels, nonzero failures and refusal to overwrite.
2. **Harden and verify.** Review malformed CSV quoting, extreme intervals, consistency of saved counts and anonymous metadata. Run the checks below and exercise the release executable from a clean checkout. Restore CI and inspect both jobs. Complete the contributor, security, roadmap and project status documents.
3. **Complete M2.** Implement bounded probes of a trusted SuperTuxKart executable and offline help parsing, then a budgeted dry run with manual fallback. Verify the installed build's actual options. Never execute instructions from fixture data.
4. **Measure before optimizing.** Use a trusted installation and isolated settings for the Black Forest replay. Match camera, build, power, capture window and resolutions. Establish stock and native-low controls, measure A/A noise, then test one change at a time. Continue through the roadmap when dependencies allow.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

## Evidence limits

The development host reported an i7-7500U, Intel HD 620 and roughly 12 GB of memory. The reference ThinkPad T460 with HD 520 remains untested. Initial checks found no SuperTuxKart or PresentMon installation. No game capture or performance gain has been verified. Presentation cadence differs from displayed FPS. Keep raw captures, user paths, game assets and credentials local.
