# Contributing

Use stable Rust, a native linker, Clippy and rustfmt. Include a small synthetic regression case with a fix. Keep changes focused and explain behavior, limits and unexecuted checks. Run from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

Exercise the release binary with the README examples. Both CI jobs use these checks. Review staged files for identifying data. Use only original fixtures, never game files or actual captures. Redistribution terms remain undecided.
