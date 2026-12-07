# TrguiNG egui port

An egui rewrite of the TrguiNG Transmission remote GUI. One shared UI core
(`trguing-core`) compiled into two binaries:

* `trguing-native` — desktop window (eframe/winit, `ureq` transport).
* `trguing-web` — WASM bundle served as static assets by the transmission
  daemon (`TRANSMISSION_WEB_HOME`) or any static file server.

Scope: skeleton and basic operation only — polling the torrent list, the
torrent table with sorting, torrent details, filter panel (status/directories/
labels/trackers), and search. No torrent creation, settings, or other toolbar
actions except search.

## Layout

| crate | role |
| --- | --- |
| `trguing-core` | RPC client, polling protocol, app state, egui UI |
| `trguing-native` | native window + thread-based polling |
| `trguing-web` | WASM entry + async polling task, served as static assets |

## Native build

```sh
cargo run -p trguing-native            # http://localhost:9091/transmission/rpc
cargo run -p trguing-native -- URL USER PASS
```

The URL/user/pass also come from `TRANSMISSION_URL`, `TRANSMISSION_USER`,
`TRANSMISSION_PASS` (CLI args win).

Server tabs mirror the original's tab strip: `app.openTabs`, `app.lastTab`
and `app.showTabStrip` from the config document. The strip sits above the
toolbar with a close button per tab and a "+" menu for configured servers
that are not open yet; `mod+TAB` / `mod+shift+TAB` cycle through tabs. Each
open tab is an independent session (connection plus app state) and only the
active tab polls. With no open tabs the window shows a button per configured
server; with no configured servers at all it falls back to a single implicit
tab from CLI args, env or localhost.

## Web build

```sh
rustup target add wasm32-unknown-unknown
./build-web.sh    # cargo --release + wasm-bindgen + wasm-opt -Oz
```

The release profile (`opt-level = "z"`, fat LTO, `codegen-units = 1`,
`panic = "abort"`, `strip = "debuginfo"`) plus `wasm-opt -Oz` keep the bundle
small; `trguing-web` also builds `eframe` without its default features
(no wgpu/accesskit, glow WebGL painter instead). `strip = "debuginfo"` keeps
the `target_features` custom section that wasm-bindgen and the browser need;
`wasm-opt --strip-debug` then drops the name section. Without wasm-opt the
script still produces a working (larger) bundle.

Serve `trguing-web/` (its `index.html` plus `pkg/`) from the daemon
(`TRANSMISSION_WEB_HOME`) or any static server. The RPC endpoint is always
the relative `../rpc` path against the page URL — the same same-origin
connection the React web build uses — so server entries in the config are
ignored by the web build.

## Config compatibility

The port reads the same config document format the React app uses, but
keeps its own file so the original config is never modified:

* Native: `trguing-rs.json` in the platform config directory straight up
  (`$XDG_CONFIG_HOME` or `~/.config`, `~/Library/Application Support`,
  `%APPDATA%`). When it does not exist it is seeded once from the React
  app's `trguing.json` in the same directory, which is only ever read.
* Web: the `trguing-config-rs` localStorage key, seeded once from the
  React app's `trguing-config` key when absent.

Applied fields: table column visibility, order, widths and sort, filter-section and
status-filter visibility, filters/details panel toggles, compact and
recursive directories, sizes in filters, progressbar style (`animatedProgressbars`,
`colorfulProgressbars`, legacy `progressbarStyle`), and the first configured server as
connection fallback (CLI args and `TRANSMISSION_*` env win; passwords are
deobfuscated with the React app's scheme). Native also restores the window
size and writes it back on graceful exit, and honors the tab strip fields
(`app.openTabs`, `app.lastTab`, `app.showTabStrip`). The web build ignores
server settings and the tab fields and always talks to `../rpc`.
Columns resize by dragging the right edge of the header; widths persist to
`interface.tables.torrents.columnSizes` like the React app.

Writes are diff-only: fields equal to what the document already holds are
left alone, so an untouched document round-trips byte-identical and foreign
sections (servers, app, theme, `configVersion`, ...) survive. Unknown column
ids and filter sections are ignored, missing ones appended, like the React
app's sanitize step.

## Notes

* The RPC session id handshake (`409` → retry with `X-Transmission-Session-Id`)
  is handled in `trguing-core::transport` for both platforms.
* On `wasm32-unknown-unknown` std `SystemTime::now` and `Instant::now` panic
  ("time not implemented on this platform"); the web crate uses the JS clock
  (`js_sys::Date::now`) for wall-clock needs (`trguing_core::format::now_epoch_secs`,
  `trguing_web::now_ms`).