> This file is generated automatically by the `forge` skill (`scan` tool). Do not edit it by hand: the next `scan` run overwrites it.

# Architecture of `atoman`

- Root: `/home/fuderis/Projects/crates/atoman`
- Files: 44
- Build systems: Rust (cargo)

## Cargo workspace

3 package(s).

| Crate | Version | Path | Description | Targets |
|---|---|---|---|---|
| `atoman` | 0.15.4 | `.` | Static-friendly shared state: atomic flag, lock-free-read state, concurrent map and set, plus option... | lib:atoman, example:config, example:flag, example:logger, example:map, example:state, example:tracer, test:config, test:flag, test:logger, test:shared, test:state, test:tracer |
| `atoman-config` | 0.5.1 | `crates/config` | The config implementation macros for atoman crate | proc-macro:atoman_config |
| `atoman-log` | 0.1.2 | `crates/log` | The log implementation macros for atoman crate | proc-macro:atoman_log |

### Dependencies between workspace crates

- `atoman` -> atoman-config, atoman-log

### `atoman` 0.15.4

- Path: `.`
- Description: Static-friendly shared state: atomic flag, lock-free-read state, concurrent map and set, plus optional config files, async logger and log tracer.
- Info: edition 2024, rust 1.88, license MIT
- Repository: https://github.com/fuderis/atoman-rs
- Targets:
  - `atoman` [lib] `src/lib.rs`
  - `config` [example] `examples/config.rs` (requires features: toml-config)
  - `flag` [example] `examples/flag.rs`
  - `logger` [example] `examples/logger.rs` (requires features: logger)
  - `map` [example] `examples/map.rs`
  - `state` [example] `examples/state.rs`
  - `tracer` [example] `examples/tracer.rs` (requires features: logger, tracer)
  - `config` [test] `tests/config.rs`
  - `flag` [test] `tests/flag.rs`
  - `logger` [test] `tests/logger.rs`
  - `shared` [test] `tests/shared.rs`
  - `state` [test] `tests/state.rs`
  - `tracer` [test] `tests/tracer.rs`
- Features: `config` = [dep:atoman-config, dep:serde, dep:chrono, tokio/fs], `default`, `full` = [config, json-config, toml-config, logger, tracer], `json-config` = [config, dep:serde_json], `logger` = [dep:atoman-log, dep:tracing, dep:tracing-subscriber, dep:chrono, dep:bytes, tokio/fs, tokio/io-util, tokio/rt], `toml-config` = [config, dep:toml, dep:toml_edit], `tracer` = [dep:regex, dep:chrono, tokio/fs, tokio/io-util, tokio/rt, tokio/time]
- Dependencies (15): `atoman-config` ^0.5.1 (optional; path crates/config), `atoman-log` ^0.1.2 (optional), `arc-swap` ^1.8.0, `bytes` ^1.11.1 (optional), `chrono` ^0.4.42 (optional), `dashmap` ^6.1.0, `macron` ^0.8.1 (features derive), `regex` ^1.12.3 (optional), `serde_json` ^1.0.148 (optional), `serde` ^1.0.228 (optional; features derive), `tokio` ^1.54.1 (features sync), `toml_edit` ^0.25.21 (optional; features parse+display), `toml` ^1.0.0 (optional), `tracing-subscriber` ^0.3.23 (optional; features std+registry), `tracing` ^0.1.44 (optional; features std)
- Dev-dependencies (1): `tokio` ^1.54.1 (features macros+rt-multi-thread+time)

### `atoman-config` 0.5.1

- Path: `crates/config`
- Description: The config implementation macros for atoman crate
- Info: edition 2024, license MIT
- Repository: https://github.com/fuderis/atoman-rs/blob/main/crates/config
- Targets:
  - `atoman_config` [proc-macro] `crates/config/src/lib.rs`
- Dependencies (4): `heck` ^0.4, `proc-macro2` ^1.0.95, `quote` ^1.0.39, `syn` ^2.0.100 (features full+parsing+extra-traits)

### `atoman-log` 0.1.2

- Path: `crates/log`
- Description: The log implementation macros for atoman crate
- Info: edition 2024, license MIT
- Repository: https://github.com/fuderis/atoman-rs/blob/main/crates/log
- Targets:
  - `atoman_log` [proc-macro] `crates/log/src/lib.rs`
- Dependencies (3): `proc-macro2` ^1.0.95, `quote` ^1.0.39, `syn` ^2.0.100 (features full+parsing+extra-traits)

## File tree

Descriptions are the first lines of the `//!` comments (3 of 35 Rust files have one).

```text
atoman/
├── crates/
│   ├── config/
│   │   ├── src/
│   │   │   └── lib.rs
│   │   └── Cargo.toml
│   └── log/
│       ├── src/
│       │   └── lib.rs
│       └── Cargo.toml
├── examples/
│   ├── config.rs
│   ├── flag.rs
│   ├── logger.rs
│   ├── map.rs
│   ├── state.rs
│   └── tracer.rs
├── src/
│   ├── config/
│   │   ├── docs.rs — Doc comments of config types, captured by `#[atoman::config]` / `#[derive(ConfigDocs)]`.
│   │   ├── error.rs
│   │   ├── mod.rs
│   │   └── toml_doc.rs — TOML rendering with comments: doc comments from code + comments already present in the file.
│   ├── flag/
│   │   ├── guard.rs
│   │   └── mod.rs
│   ├── logger/
│   │   ├── error.rs
│   │   └── mod.rs
│   ├── shared/
│   │   ├── map.rs
│   │   ├── mod.rs
│   │   └── set.rs
│   ├── state/
│   │   ├── guard.rs
│   │   └── mod.rs
│   ├── tracer/
│   │   ├── filters.rs
│   │   ├── log.rs
│   │   ├── merger.rs
│   │   ├── mod.rs — Asynchronous multi-source log tracer with chronologically ordered output.
│   │   └── source.rs
│   ├── error.rs
│   ├── lib.rs
│   └── prelude.rs
├── tests/
│   ├── config.rs
│   ├── flag.rs
│   ├── logger.rs
│   ├── shared.rs
│   ├── state.rs
│   └── tracer.rs
├── Cargo.toml
├── LICENSE.md
└── README.md
```
