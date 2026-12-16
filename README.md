[![github]](https://github.com/fuderis/atoman-rs)&ensp;
[![crates-io]](https://crates.io/crates/atoman)&ensp;
[![docs-rs]](https://docs.rs/atoman)

[github]: https://img.shields.io/badge/github-8da0cb?style=for-the-badge&labelColor=555555&logo=github
[crates-io]: https://img.shields.io/badge/crates.io-fc8d62?style=for-the-badge&labelColor=555555&logo=rust
[docs-rs]: https://img.shields.io/badge/docs.rs-66c2a5?style=for-the-badge&labelColor=555555&logo=docs.rs

# Atoman

Small building blocks for **shared state in `static` items**, safe across threads and async tasks:

* `Flag` – atomic boolean.
* `State<T>` – lock-free reads, serialized copy-on-write updates.
* `SharedMap` / `SharedSet` – lazy `static`-friendly wrappers over [`DashMap`] / [`DashSet`].
* `Config` / `ConfigExt` – global config file (`TOML`/`JSON`) with atomic saves *(feature)*.
* `Logger` – async file logger on top of `tracing` *(feature)*.
* `Tracer` – follows log files and filters entries *(feature)*.

[`DashMap`]: https://docs.rs/dashmap
[`DashSet`]: https://docs.rs/dashmap

## Features

The core (`Flag`, `State`, `SharedMap`, `SharedSet`) needs only `tokio/sync`.
Each module enables just the tokio parts it uses:

| Feature       | Adds                         | tokio features                  |
|---------------|------------------------------|---------------------------------|
| `config`      | `Config` (needs a format)    | `fs`                            |
| `toml-config` | `config` + TOML              | `fs`                            |
| `json-config` | `config` + JSON              | `fs`                            |
| `logger`      | `Logger`                     | `fs`, `io-util`, `rt`           |
| `tracer`      | `Tracer`                     | `fs`, `io-util`, `rt`, `time`   |
| `full`        | everything above             |                                 |

## Examples

### Flag
```rust
use atoman::Flag;

static BUSY: Flag = Flag::new(false);

fn main() {
    // `enable` returns the previous value: exactly one caller sees `false`.
    assert!(!BUSY.enable());
    assert!(BUSY.is_enabled());

    BUSY.disable();
    {
        let _guard = BUSY.guard(); // disabled again on drop
        assert!(BUSY.is_enabled());
    }
    assert!(BUSY.is_disabled());
}
```

### State
```rust
use atoman::State;

static COUNTER: State<u32> = State::new(|| 10);

#[tokio::main]
async fn main() {
    // reads never block
    assert_eq!(*COUNTER.get(), 10);

    COUNTER.set(15).await;

    // writers are serialized; the value is cloned only on first mutation
    *COUNTER.lock().await += 1;
    assert_eq!(*COUNTER.get(), 16);
}
```

### SharedMap / SharedSet
Both dereference to the `dashmap` type, so its whole API is available.
Values are stored as is: if one needs a lock, choose it yourself,
e.g. `SharedMap<K, Arc<tokio::sync::RwLock<V>>>`.

> Don't keep a `get()`/`iter()` reference across an `.await`: clone the value
> (or its `Arc`) out and drop the reference first.

```rust
use atoman::{SharedMap, SharedSet};

static USERS: SharedMap<u64, String> = SharedMap::new();
static ONLINE: SharedSet<u64> = SharedSet::new();

fn main() {
    USERS.insert(1, "alice".into());
    ONLINE.insert(1);

    assert_eq!(*USERS.get(&1).unwrap(), "alice");
    assert!(ONLINE.contains(&1));

    *USERS.entry(2).or_default() += "bob";
    assert_eq!(USERS.len(), 2);
}
```

### Config [feature `toml-config` / `json-config`]
`#[derive(Config)]` turns a struct into a global config file. The format is chosen by the file extension.
```rust,ignore
use atoman::{Config, ConfigExt};

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, Config)]
struct App {
    /// Listen port.
    port: u16,
}

#[tokio::main]
async fn main() -> atoman::Result<()> {
    // reads the file, or creates it with defaults
    App::init("conf/app.toml").await?;
    println!("{}", App::get().port); // lock-free read

    {
        let mut app = App::lock().await;
        app.port = 8080;
        app.save().await?; // atomic: temp file + rename
    }

    // pick up edits made by someone else
    App::update().await?;
    Ok(())
}
```
The file work (`save`, `read`, `write`, `check`, `update`, ...) is implemented by default in the `ConfigExt` trait;
the derive adds only `init`, `get` and `lock`.

Doc comments (`///`) of the struct and its fields are written to a `TOML` file as `#` comments on creation,
and comments already in the file are kept on every save. Enums and nested structs of the config
use `#[derive(Config)]` too (nested structs also need `#[config(nested)]`, enums list their unit variants).
`serde` attributes `rename`, `rename_all`, `skip`, `flatten` are respected. `JSON` has no comments.

See [`examples/config.rs`](examples/config.rs).

### Logger [feature `logger`]
```rust,ignore
use atoman::{Level, Logger, info, log};

#[tokio::main]
async fn main() -> atoman::Result<()> {
    Logger::init(".app/logs", 10).await?; // dir, number of log files to keep
    Logger::set_level(Level::DEBUG).await;

    handle(342);

    Logger::flush().await; // before exit
    Ok(())
}

#[log(uid = %uid)] // wraps the function into a tracing span
fn handle(uid: u64) {
    info!("hello");
}
```

### Tracer [feature `tracer`]
```rust,ignore
use atoman::tracer::{Filters, Source, Tracer};
use std::time::Duration;

#[tokio::main]
async fn main() {
    // name, log directory, print matches, skip existing content
    let sources = vec![Source::new("app", ".app/logs", true, true)];
    let filters = Filters::new(&[], &[("uid", "342")]);

    let _tracer = Tracer::trace(sources, Duration::from_millis(100), filters).await;
    tokio::time::sleep(Duration::from_secs(10)).await;
}
```

## License & Feedback:

> Distributed under the [MIT](https://github.com/fuderis/atoman-rs/blob/main/LICENSE.md) license.

You can contact me via [GitHub](https://github.com/fuderis) or send a message to my [E-Mail](mailto:synapdrake@ya.ru).
This library is actively evolving, and your suggestions and feedback are always welcome!
