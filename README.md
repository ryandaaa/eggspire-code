# Eggspire Code

Native Rust desktop client (**GPUI** via `gpui-kit`) dan CLI untuk server `t3code-cleaned` (branch `eggspire/thin-server`, bebas telemetri, 3 provider bawaan: Claude, Codex, Kiro + ACP Registry).

## Struktur Workspace

- `crates/t3-proto` — Wire framing Effect RPC JSON (`Request`, `Ack`, `Interrupt`, `Ping`, `Exit`, `Chunk`, `Pong`), katalog 67 method hasil generator (`src/generated.rs`), model domain, unified diff parser, dan builder command V2.
- `crates/t3-client` — Async WebSocket client (`tokio-tungstenite`) dengan auto-`Ack` & silent reconnect, auth (`/.well-known/t3/environment`, `/api/auth/websocket-ticket/rpc`, `/oauth/token`, OS keyring + fallback file `0600`), state cache (`ClientStateStore`), terminal buffer (`alacritty_terminal`), notifikasi desktop (`notify-rust`), dan live E2E test suite (`tests/e2e_live_server.rs`).
- `crates/eggspire-code-cli` — CLI untuk `probe`, `providers`, `list`, `create-thread`, `send`, `approve`, `diff`, `revert`, `usage`, `storage`, `terminal`.
- `crates/t3-ui` — Aplikasi desktop GPUI (Milestone 1 + Milestone 2): 5 layar utama (**Main / Daftar kerja**, **Thread**, **Split 520px**, **Diff**, **Providers**, plus **Pengaturan** & **Cari `Ctrl K`**), tema Terang & Gelap (font **Onest**), drawer Terminal tertanam, Subagent, dan headless GPUI UI test suite (`tests/ui_e2e.rs`).
- `tools/gen/generate.mjs` — Script generator yang membaca `t3code-cleaned/packages/contracts/src/rpc.ts` untuk memperbarui `crates/t3-proto/src/generated.rs` dan `schemas/rpc_catalog.json`.

## Menjalankan Server (`t3code-cleaned`)

```bash
cd ../t3code-cleaned
vp i
vp run --filter t3 build
node apps/server/dist/bin.mjs serve --no-browser --port 3773
```

Ambil token sesi lokal di terminal lain:

```bash
node apps/server/dist/bin.mjs auth session issue --label desktop --json
```

## Menjalankan Desktop App & CLI

```bash
# Desktop UI (terhubung ke server live)
EGGSPIRE_SERVER_URL=http://127.0.0.1:3773 \
EGGSPIRE_TOKEN="<token>" \
cargo run -p t3-ui --bin eggspire-code

# Atau tanpa server (mode pratinjau lokal dengan data contoh lengkap)
cargo run -p t3-ui --bin eggspire-code

# CLI
cargo run -p eggspire-code-cli -- --url http://127.0.0.1:3773 --token "<token>" probe
cargo run -p eggspire-code-cli -- --url http://127.0.0.1:3773 --token "<token>" providers
cargo run -p eggspire-code-cli -- --url http://127.0.0.1:3773 --token "<token>" list
```

## Menjalankan Semua Test (Unit + Live Server E2E + Headless GPUI UI)

Pastikan `t3code-cleaned` berada di sibling directory `../t3code-cleaned` (sudah di-build) dan Node 24+/26 ada di `PATH`:

```bash
cargo test --workspace
```

## Regenerasi Kontrak RPC

```bash
node tools/gen/generate.mjs ../t3code-cleaned
```
