# AGENTS.md

TrguiNG — remote GUI for the Transmission torrent daemon. Rewrite of
[transgui](https://github.com/transmission-remote-gui/transgui) built on
[Tauri](https://tauri.app). Frontend: TypeScript + React 18 +
[Mantine](https://mantine.dev). Backend: Rust. License: AGPL-3.0 (`LICENSE.txt`).
Requires Transmission 2.40+.

## Two run modes

1. **Native app** (Windows/Linux/macOS): Tauri shell, multi-tab server
   connections, tray, torrent creation, geoip, notifications.
2. **Web GUI**: the same frontend bundle served by the transmission daemon
   itself via `$TRANSMISSION_WEB_HOME`. Single server, no Tauri APIs.

Mode is detected at runtime by `TAURI` in `src/taurishim.ts`
(`window.__TAURI__` presence). Tauri-only code paths must stay behind that flag
and the shim's stub functions (which reject outside Tauri).

## Architecture

### Frontend (`src/`, TypeScript/React)

- `index.tsx` — entry: loads `Config`, lazy-loads `TauriApp` vs `WebApp`,
  wires Tauri window events.
- `config.ts` — `Config` model persisted as `trguing.json` in the OS config
  dir (via `taurishim` read/write helpers). Servers, table settings, filters,
  theme, settings.
- `rpc/client.ts` — `TransmissionClient`: transmission RPC over HTTP. In the
  native app, requests go through the Rust proxy at `http://127.0.0.1:44321`
  (`RUST_BACKEND`); in web mode, directly to the server. Request batching via
  `@yornaath/batshit`.
- `rpc/transmission.ts` — RPC field name constants per the transmission
  rpc-spec. `rpc/torrent.ts` — torrent types.
- `queries.ts` — TanStack Query hooks/keys (torrent list, session, details,
  mutations). `clientmanager.ts` — per-server client registry; resets cached
  queries on session-id reset.
- `cachedfiletree.ts` — file tree cache built from torrent-get responses.
- `components/` — UI: `app.tsx` (providers, tabs), `server.tsx`,
  `servertabs.tsx`, `tables/` (TanStack Table + virtual), `modals/`,
  `filters.tsx`, `details.tsx`, `statusbar.tsx`, `piecescanvas.tsx`,
  `contextmenu.tsx`, `mantinetheme.tsx`.
- `hotkeys.ts`, `trutil.ts`, `themehooks.tsx`, `flagsshim.ts` (lazy flag-icons
  CSS, Tauri-only).
- `tsconfig.json` `baseUrl: src` → imports are root-absolute, e.g.
  `import { ... } from "rpc/client"`, `"components/app"`, `"config"`.
- SVG imported as React components via `@svgr/webpack` (`src/svg/`).
  `src-svg/` holds editable icon sources; `src/svg/icons/` are the copies the
  app builds against (they differ; keep both in sync manually).

### Backend (`src-tauri/`, Rust, Tauri 2.12)

- `main.rs` — builder: plugins, `invoke_handler` command list, managed state
  (`ListenerHandle`, `TorrentCacheHandle`, `PollerHandle`, `MmdbReaderHandle`,
  `CreationRequestsHandle`, `HttpClients`), macOS menu/URI handling. New
  commands MUST be added to `generate_handler!` and capabilities.
- `ipc.rs` — local hyper HTTP server on `127.0.0.1:44321` with CORS restricted
  to Tauri origins (dev: `http://localhost:8080`). Routes: `/args` (CLI
  torrent/magnet args), `/post` (proxy fetch), `/torrentget` (proxy fetch +
  cache processing), `/iplookup` (geoip). `X-TrguiNG-Toast`/`X-TrguiNG-Sound`
  headers control notification/sound side effects.
- `poller.rs` — background tokio loop per server: polls `torrent-get`
  (id/name/status), handles `X-Transmission-Session-Id` 409 retry, fires
  toast/sound on status changes.
- `torrentcache.rs` — per-server torrent cache; diff/partial-update processing
  of proxied `torrent-get` responses, completion notifications.
- `createtorrent.rs` — multi-threaded torrent hashing via the
  `lava_torrent` fork (git dep in `Cargo.toml`).
- `geoip.rs` — `maxminddb` lookup against `src-tauri/dbip.mmdb` (bundled as a
  Tauri resource; NOT in git).
- `tray.rs`, `sound.rs` (rodio mp3 ping), `integrations.rs` (Windows registry
  file-type/autorun), `macos.rs` (menu).
- `capabilities/app.json` — Tauri permission scope; `$CONFIG/trguing.json` is
  the only fs scope.

## Build & dev

Prereqs: Node 20+, Rust (see README), geoip db:

```
wget -nv -O src-tauri/dbip.mmdb "https://github.com/openscopeproject/TrguiNG/releases/latest/download/dbip.mmdb"
```

- `npm install`
- `npm run build` → `tauri build`: webpack prod bundle in `dist/`, release
  binary in `src-tauri/target/release`, installer bundles in
  `src-tauri/target/release/bundle/` (app, appimage, deb, rpm, nsis, msi).
- Dev (run in parallel): `npm run webpack-serve` (webpack dev server on
  :8080, hot reload of `src/`) + `npm run tauri-dev` (rebuilds on `src-tauri/`
  changes).
- `npm run webpack-prod` alone builds the web bundle into `dist/` (usable as
  `TRANSMISSION_WEB_HOME`).
- `webpack.common.mjs` writes `src/build/version.json` (git describe +
  tauri.conf version) on every build; override with `TRGUING_VERSION` env.
  `src/build/` is generated and gitignored.

Linux build deps (CI): libgtk-3-dev, webkit2gtk-4.1, libappindicator3-dev,
librsvg2-dev, patchelf, libasound2-dev, libfontconfig-dev.

## Lint & CI

- TS: `npx eslint src/` — eslint 9 flat config (`eslint.config.mjs`,
  eslint-config-love + @stylistic). Rules: 4-space indent, double quotes,
  semicolons, always-multiline comma dangle, separate `type` imports,
  react-hooks rules enforced. Prettier config is tabWidth 4 only; formatting
  is eslint-driven (VS Code formatOnSave uses eslint).
- Rust: `cargo clippy` in `src-tauri/` (CI runs it with a `touch
  src-tauri/dbip.mmdb` stub).
- CI (`.github/workflows/`): `lint.yml` (eslint on `src/`, clippy on
  `src-tauri/`, path-filtered), `build.yml` (matrix cross-builds, web zip,
  release on tag, AUR publish via `ci/generate_pkgbuild.py`),
  `weekly_check_commits.yml` (triggers weekly builds).
- No test suite in the repo. Verify changes by running the app (dev server +
  tauri) or the webpack bundle as a web interface.

## Conventions

- Every source file (TS and Rust) starts with the AGPL-3.0 copyright header.
  New files must include it.
- Version is kept in sync across `package.json`, `package-lock.json`,
  `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` by `update_version.sh
  <version>` (creates `*.bkp` backups, gitignored).
- Icons: edit SVG, export 1024px PNG, then `cargo tauri icon ./icons/app.png`
  from `src-tauri` (see `src-tauri/icons/README.md`).
- `Cargo.toml` is pinned to LF line endings via `.gitattributes`.
- Release profile: `panic=abort`, `lto=true`, `opt-level="s"` — keep the
  binary small; avoid heavy runtime deps.
- Gitignored: `node_modules`, `dist`, `src/build`, `*.mmdb`, `*bkp`,
  `webpack-report.html`, `.vscode`.

## Gotchas

- `src-tauri/dbip.mmdb` must exist for `cargo build`/clippy (tauri build
  script bundles it as a resource); CI touches an empty stub.
- The Rust IPC proxy is single-instance on port 44321; the dev webpack server
  origin (`http://localhost:8080`) is the only allowed CORS origin outside the
  packaged app.
- Frontend↔backend data flow: `torrent-get` responses proxied through
  `/torrentget` are parsed in Rust (`torrentcache.rs`) to drive tray,
  notifications, and sound — frontend state and Rust cache must stay
  consistent (see `clientmanager.ts` session-id query invalidation).
- Tauri commands and capabilities must be updated together when adding
  native features.
