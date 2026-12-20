# Ember

Ember is a lightweight, offline Rust CLI for investigating frame pacing on low-end PCs. The reference target is a ThinkPad T460 with Intel HD 520. No game performance improvement has been verified.

[Development handoff](docs/NEXT_SESSION.md) | [Benchmark protocol](docs/BENCHMARKS.md) | [Roadmap](ROADMAP.md) | [Original specification](Ember%20Engineering/EMBER_ENGINEERING.md)

## Build and reproduce

Use stable Rust, Cargo and a native linker. On Windows use the Visual Studio C++ build tools and Windows SDK. From a clean checkout run the following. Use new output names on subsequent imports.

```sh
cargo build --release --locked
./target/release/ember doctor --json
./target/release/ember import --csv tests/fixtures/stock.csv --manifest tests/fixtures/stock.json --out runs/stock.json
./target/release/ember import --csv tests/fixtures/candidate.csv --manifest tests/fixtures/candidate.json --out runs/candidate.json
./target/release/ember compare runs/stock.json runs/candidate.json --json
./target/release/ember discover stk
./target/release/ember analyze stk --help-file tests/fixtures/stk-help.txt
./target/release/ember plan stk --help-file tests/fixtures/stk-help.txt --target-fps 30 --budget-min 18 --dry-run
```

Append `--json` for machine-readable output. Use `--help` to list commands. Discovery checks common system locations without executing a match or establishing trust. To inspect a trusted installation replace `--help-file FILE` with `--exe ABSOLUTE_PATH`. This executes help and version probes even during planning. Offline help cannot launch programs. No benchmark runs automatically.

| Evidence | Result |
| --- | --- |
| Synthetic stock | 100 intervals, 3070 ms, 32.5733 FPS, 30 ms P99, 10 FPS 1% low |
| Synthetic candidate | 100 intervals, 2971 ms, 33.6587 FPS, 29 ms P99, 10 FPS 1% low |
| Local diagnostics | Windows hardware discovery exercised. See [progress](docs/PROGRESS.md). |
| Game performance | No real capture or verified uplift |

Both fixtures are short. FPS here describes application presentation cadence. A single comparison is descriptive. See [limitations](docs/KNOWN_ISSUES.md) and [contributor checks](CONTRIBUTING.md). Redistribution terms remain undecided.
