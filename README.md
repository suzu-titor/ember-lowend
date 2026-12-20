# Ember

**[Start here on a new machine — development handoff](docs/NEXT_SESSION.md)** · [Ember Engineering](Ember%20Engineering/) · [Full specification](Ember%20Engineering/EMBER_ENGINEERING.md)

Ember is a public research prototype for measuring frame pacing on low-end PCs. The Rust library reads legacy PresentMon traces and calculates frame-time statistics. The CLI is unfinished. No game performance gain has been verified.

## Check the snapshot

Use current stable Rust with Cargo and a working platform linker.

```sh
git clone https://github.com/suzu-titor/ember-lowend.git
cd ember-lowend
cargo test --locked --lib
```

The test data is synthetic. Tests run without a game, GPU or collector. The [handoff](docs/NEXT_SESSION.md) lists verified checks, unfinished work, draft locations and the next acceptance test.

No redistribution license has been selected.
