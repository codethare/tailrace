<!--
SPDX-FileCopyrightText: © 2026 Julian Andrews
SPDX-License-Identifier: AGPL-3.0-or-later
-->

# Logging systems in three Wayland compositors/WMs (primary-source survey)

All evidence below was read from the projects' own repositories (`main` branch as fetched). No blog posts or secondary summaries are used. Line numbers are given only where they could be counted reliably from the fetched file text; where the forge view does not expose line numbers this is stated instead of guessed.

## 1. niri — Rust, Wayland compositor

**Logging library: `tracing` + `tracing-subscriber` (with `log` bridged in).**

Dependencies (`Cargo.toml`, <https://raw.githubusercontent.com/niri-wm/niri/main/Cargo.toml>):

```toml
# [workspace.dependencies]
tracing = { version = "0.1.44", features = ["max_level_trace", "release_max_level_debug"] }
tracing-subscriber = { version = "0.3.23", features = ["env-filter"] }

# [dependencies]
log = { version = "0.4", features = ["max_level_trace", "release_max_level_debug"] }
tracing-subscriber.workspace = true
tracing.workspace = true
```

- No `env_logger`, `fern`, `simplelog`, `tracing-journald`, `tracing_appender`, or `human-panic` anywhere in `[dependencies]` or `[workspace.dependencies]`; the complete `[dependencies]` key list was checked (direct evidence).
- `Cargo.lock` contains `tracing-log` 0.2.0 as a dependency of `tracing-subscriber`, and contains **no** `tracing-journald` and **no** `env_logger` (direct evidence, <https://raw.githubusercontent.com/niri-wm/niri/main/Cargo.lock>).
- `tracing-subscriber` is pulled in with default features (no `default-features = false`). `tracing-log`, `ansi`, `fmt`, `registry` are default features of `tracing-subscriber`; `env-filter` is optional and is explicitly enabled (<https://docs.rs/crate/tracing-subscriber/latest/features>). *Interpretation:* `log`-crate records emitted by dependencies (smithay, calloop, …) are captured by the same subscriber via `tracing-log`; this is why niri keeps a `log` dependency with matching `*_max_level_*` features.

Initialisation — a single site, `src/main.rs` in `fn main()` (<https://raw.githubusercontent.com/niri-wm/niri/main/src/main.rs>):

```rust
#[macro_use]                 // line 2
extern crate tracing;
use tracing_subscriber::EnvFilter;                                          // line 32
const DEFAULT_LOG_FILTER: &str = "niri=debug,smithay::backend::renderer::gles=error"; // line 34
...
let directives = env::var("RUST_LOG").unwrap_or_else(|_| DEFAULT_LOG_FILTER.to_owned()); // line 52
let env_filter = EnvFilter::builder().parse_lossy(directives);               // line 53
tracing_subscriber::fmt()                                                   // line 54
    .compact()
    .with_writer(io::stderr)
    .with_env_filter(env_filter)
    .with_ansi_sanitization(false)
    .init();                                                                // line 59
```

- **Destination:** stderr (`io::stderr`), compact format, ANSI colour enabled and ANSI-escaping sanitisation disabled. No journald layer, no file appender, no custom `Layer` impl in the init block.
- **Levels/filtering:** `EnvFilter` directives from `RUST_LOG`; when unset, the in-tree default `niri=debug,smithay::backend::renderer::gles=error`. Ceiling is compile-time: `max_level_trace` / `release_max_level_debug` on `tracing` and `log` mean `trace!` does not exist in release builds.
- `src/lib.rs` has only `#[macro_use] extern crate tracing;` and no subscriber init; `src/niri.rs` has none either → `src/main.rs` is the only init site of the compositor binary (direct evidence for those two files).
- Shipped systemd unit `resources/niri.service` contains only `ExecStart=niri --session` and no `StandardOutput=`/`StandardError=` lines (<https://raw.githubusercontent.com/niri-wm/niri/main/resources/niri.service>); `resources/niri-session` mentions neither `RUST_LOG` nor output redirection. *Inference:* under systemd, logs reach the journal via inherited stderr, not via a journald appender.
- Project docs state the convention explicitly: "Niri uses `tracing` for logging", with level meanings and the note that `trace!` messages "are *compiled out* of release builds" (<https://niri-wm.github.io/niri/Development%3A-Developing-niri.html>, project-generated docs site).

## 2. orilla — Rust, river *window manager* (not a compositor)

**What it is:** "orilla is a Rust-based window manager for the [river](https://codeberg.org/river/river) Wayland compositor." (`README.md`, <https://git.sr.ht/~hokiegeek/orilla/blob/main/README.md>). It is a Cargo workspace with three members (`Cargo.toml`: `crates/orilla-core`, `crates/orilla`, `crates/orilla-run`) and is launched from river's `init` script.

**Logging library: `tracing` + `tracing-subscriber` (`env-filter`), initialised inside the library.**

Dependencies, `crates/orilla/Cargo.toml` (<https://git.sr.ht/~hokiegeek/orilla/blob/main/crates/orilla/Cargo.toml>):

```toml
[dependencies]
orilla-core = { path = "../orilla-core", version = "0.1" }
bitflags = "2"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
csscolorparser = "0.8.2"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
wayland-client = "0.31"
wayland-scanner = "0.31"
xkeysym = "0.2.1"
```

Init — inside `Orilla::run()` in `crates/orilla/src/lib.rs` (<https://git.sr.ht/~hokiegeek/orilla/blob/main/crates/orilla/src/lib.rs>):

```rust
use tracing::{debug, info, trace, warn};
use tracing_subscriber::EnvFilter;

    pub fn run(self) -> Result<(), Box<dyn Error>> {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::from_default_env())
            .try_init();

        info!("starting orilla");
```

The library then logs through `tracing` throughout, e.g. `tracing::debug!("setting tags: {:?}", tags)`, `tracing::error!("failed to spawn {:?}: {e}", argv[0])`, plus `#[tracing::instrument(...)]` on some functions and `trace!` calls for tag state.

- **Destination:** stdout. `tracing_subscriber::fmt()` is used with no `.with_writer(...)`; the default writer type of the fmt builder is `fn() -> Stdout` (<https://docs.rs/tracing-subscriber/latest/tracing_subscriber/fmt/struct.SubscriberBuilder.html>). orilla does not override it.
- **Levels/filtering:** `EnvFilter::from_default_env()` → `RUST_LOG`. Per the API docs, when `RUST_LOG` is unset/empty (or only invalid directives), a default directive enabling `ERROR` is added; equivalent to `EnvFilter::builder().with_default_directive(LevelFilter::ERROR.into()).from_env_lossy()` (<https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html>).
- `try_init()` is used (not `init()`), so an already-installed global subscriber makes the call a silent no-op instead of a panic (direct evidence of `try_init`; consequence is documented API behaviour).
- **No logging crate is initialised or used by the binaries:** `crates/orilla-run/src/main.rs` has no `tracing`/`log` import and only `println!`/`eprintln!` (`eprintln!("orilla-run failed: {e}")` etc.); `template/src/main.rs` likewise only `eprintln!` on `wm.run()` failure and gets tracing implicitly from the library.
- `crates/orilla-core/Cargo.toml` has a `[package]` section with no dependencies at all.

## 3. tinyrwm — river window manager examples (C canonical; Rust/Go/Zig/Janet/Lua/OCaml variants)

**What it is:** the Codeberg API returns `full_name: river/tinyrwm`, description `Tiny river window manager examples`, language `Rust`, default branch `main` (<https://codeberg.org/api/v1/repos/river/tinyrwm>). The README states: "A tiny river window manager, implemented in various languages … `tinyrwm.c` is the canonical implementation" (<https://codeberg.org/api/v1/repos/river/tinyrwm/raw/README.md>). Trees: `c/`, `go/`, `janet/`, `lua/`, `ocaml/`, `rust/`, `zig/`, `tools/`, `.builds/`, `LICENSES/`. It is a Wayland **client** WM for river, not a compositor, and not a single-language project.

**C implementation (canonical): no logging library at all — plain `fprintf(stderr, …)`.**
Build system: Meson, `c/meson.build` — project `tinyrwm`, `c_std=c99`, dependencies `wayland-client` and `xkbcommon` only, protocol XML scanned with `wayland-scanner`; no wlroots, no log dependency (<https://codeberg.org/api/v1/repos/river/tinyrwm/raw/c/meson.build>).

`c/tinyrwm.c` includes only libc headers (`stdio.h` for `fprintf`), Wayland client headers, the generated river protocol headers, `linux/input-event-codes.h` and xkbcommon (<https://codeberg.org/api/v1/repos/river/tinyrwm/raw/c/tinyrwm.c>). There is no `wlr/util/log.h`, no `wl_log_*`, no local `log.h`. All error output is direct stderr writes:

```c
fprintf(stderr, "error: another window manager is already running\n");
fprintf(stderr, "failed to connect to Wayland server\n");
fprintf(stderr, "roundtrip failed\n");
fprintf(stderr, "river_window_manager_v1 or river_xkb_bindings_v1 not supported by the Wayland server\n");
fprintf(stderr, "dispatch failed\n");
```

No levels, no filtering, no destination other than stderr.

**Rust variant:** `rust/Cargo.toml` dependencies are `bitflags = "2.11.0"`, `wayland-backend = "0.3.14"`, `wayland-client = "0.31.13"`, `wayland-scanner = "0.31.9"` — no `log`, `tracing`, `env_logger`, or `simplelog` (<https://codeberg.org/api/v1/repos/river/tinyrwm/raw/rust/Cargo.toml>).

**Go variant:** `go/tinyrwm.go` imports the standard library `log` and calls `log.Printf("Failed to launch foot: %v", err)` (stdlib package, default flags → stderr; no levels, no filtering). No `slog`/`fmt.Fprintf(os.Stderr, …)` (<https://codeberg.org/api/v1/repos/river/tinyrwm/raw/go/tinyrwm.go>).

**Zig variant:** no logging library. `zig/src/main.zig` aliases `const fatal = std.process.fatal;` (line 10) and every failure path calls it, e.g. `fatal("Another window manager is already running.", .{})` (line 461), `fatal("Roundtrip failed.", .{})` (line 510), `fatal("Dispatch failed.", .{})` (line 531). `std.process.fatal` prints the formatted message to stderr and exits with status 1; there are no levels and no filtering, and `std.log` is never used (<https://codeberg.org/api/v1/repos/river/tinyrwm/raw/zig/src/main.zig>).

## Comparison

| Project | Kind | Language / build | Logging mechanism | Init site | Destination | Levels / filtering |
|---|---|---|---|---|---|---|
| niri | Wayland compositor | Rust / Cargo workspace | `tracing` 0.1.44 + `tracing-subscriber` 0.3.23 (`env-filter`), `log` 0.4 bridged via `tracing-log` | `src/main.rs`, `fn main`, lines ~52-59 | stderr, compact, ANSI on | `EnvFilter` from `RUST_LOG`, else `niri=debug,smithay::backend::renderer::gles=error`; `trace!` compiled out in release |
| orilla | river WM/layout library (Rust config) | Rust / Cargo workspace | `tracing` 0.1 + `tracing-subscriber` 0.3 (`env-filter`) | `crates/orilla/src/lib.rs`, `Orilla::run()` | **stdout** (fmt default writer) | `EnvFilter::from_default_env()` → `RUST_LOG`, `ERROR` default directive when unset; `try_init()` |
| tinyrwm (C, canonical) | river WM (Wayland client) | C / Meson | none — `fprintf(stderr, …)` | `c/tinyrwm.c` error paths | stderr | none |
| tinyrwm (Rust variant) | same | Rust / Cargo | none declared | — | — | none |
| tinyrwm (Go variant) | same | Go / `go.mod` | stdlib `log` | `go/tinyrwm.go` | stderr (stdlib default) | none |
| tinyrwm (Zig variant) | same | Zig / `build.zig` | none — `std.process.fatal` | `zig/src/main.zig` line 10, called on every error path | stderr (stdlib) | none — fatal only, no levels |

## Gaps and caveats

- **Line numbers:** GitHub, git.sr.ht and Codeberg HTML/raw renderings used here do not expose line numbers. niri's numbers were counted from the fetched `src/main.rs` text (file starts at `#[macro_use]`); treat them as ±1. For orilla and tinyrwm the init/error sites are cited by file + function/symbol + verbatim excerpt instead of a line number.
- orilla's dependency and init evidence is from the git `main` branch; the published crate (`orilla` 0.1.0 on docs.rs) may differ in detail (not diffed).
- Every core claim above was re-checked by the parent session against the same primary sources (niri `Cargo.toml` + `src/main.rs`, orilla `crates/orilla/Cargo.toml` + `crates/orilla/src/lib.rs`, tinyrwm `c/meson.build`, `c/tinyrwm.c`, `rust/Cargo.toml`, `zig/src/main.zig`); all matched. Only orilla's default writer (`stdout`) and niri's line numbers carry any inference, both flagged inline.
- niri: absence of a journald/file appender is inferred from the init block, the dependency list and `Cargo.lock`; no repo-wide grep was possible in this environment, so a second, non-obvious init site in a rarely built target cannot be fully excluded.

## Sources

- Kept: niri `Cargo.toml` (<https://raw.githubusercontent.com/niri-wm/niri/main/Cargo.toml>) — dependency lines for `tracing`, `tracing-subscriber`, `log`, and full `[dependencies]`/`[features]` lists.
- Kept: niri `Cargo.lock` (<https://raw.githubusercontent.com/niri-wm/niri/main/Cargo.lock>) — `tracing-log` 0.2.0 via `tracing-subscriber`; no `tracing-journald`, no `env_logger`.
- Kept: niri `src/main.rs` (<https://raw.githubusercontent.com/niri-wm/niri/main/src/main.rs>) — the only subscriber init, `DEFAULT_LOG_FILTER`, stderr writer.
- Kept: niri `src/lib.rs`, `src/niri.rs` — confirm no second init site.
- Kept: niri `resources/niri.service`, `resources/niri-session` — no output redirection, no `RUST_LOG`.
- Kept: niri project docs, "Logging Levels" (<https://niri-wm.github.io/niri/Development%3A-Developing-niri.html>) — project's own statement that it uses `tracing`; `trace!` compiled out.
- Kept: orilla `README.md`, workspace `Cargo.toml`, `crates/orilla/Cargo.toml`, `crates/orilla/src/lib.rs`, `crates/orilla-run/src/main.rs`, `crates/orilla-core/Cargo.toml`, `template/src/main.rs` (all under <https://git.sr.ht/~hokiegeek/orilla/>).
- Kept: tinyrwm `README.md`, `c/meson.build`, `c/tinyrwm.c`, `rust/Cargo.toml`, `go/tinyrwm.go` (all under <https://codeberg.org/river/tinyrwm>, fetched via the Codeberg API).
- Kept (API semantics only, not target projects): tracing-subscriber `SubscriberBuilder` default writer = stdout; `EnvFilter::from_default_env` default `ERROR` directive; crate feature defaults.
- Rejected: niri wiki page `wiki/Logging` — returned only navigation, no logging content.
- Rejected: blog post on raising niri's default log level — secondary summary; the same fact was confirmed from `src/main.rs` directly.
- Rejected: docs.rs crate summary for `orilla` — used only to discover that it is a river WM; all claims taken from the git tree.
