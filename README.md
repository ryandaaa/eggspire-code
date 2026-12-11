# Eggspire Code

Native Rust desktop client (**GPUI** via `gpui-kit`) dan CLI untuk server `t3code-cleaned` (branch `eggspire/thin-server`, bebas telemetri, 3 provider bawaan: Claude, Codex, Kiro + ACP Registry).

## Struktur Workspace

- `crates/t3-proto` — Wire framing Effect RPC JSON (`Request`, `Ack`, `Interrupt`, `Ping`, `Exit`, `Chunk`, `Pong`), katalog 67 method hasil generator (`src/generated.rs`), model domain, unified diff parser, dan builder command V2.
- `crates/t3-client` — Async WebSocket client (`tokio-tungstenite`) dengan auto-`Ack` & silent reconnect, auth (`/.well-known/t3/environment`, `/api/auth/websocket-ticket/rpc`, `/oauth/token`, OS keyring + fallback file `0600`), state cache (`ClientStateStore`), terminal buffer (`alacritty_terminal`), notifikasi desktop (`notify-rust`), dan live E2E test suite (`tests/e2e_live_server.rs`).
- `crates/eggspire-code-cli` — CLI untuk `probe`, `providers`, `list`, `create-thread`, `send`, `approve`, `diff`, `revert`, `usage`, `storage`, `terminal`.
- `crates/t3-ui` — Aplikasi desktop GPUI (Milestone 1 + Milestone 2): 5 layar utama (**Main / Daftar kerja**, **Thread**, **Split 520px**, **Diff**, **Providers**, plus **Pengaturan** & **Cari `Ctrl K`**), tema Terang & Gelap (font **Onest**), drawer Terminal tertanam, Subagent, dan headless GPUI UI test suite (`tests/ui_e2e.rs`).
- `tools/gen/generate.mjs` — Script generator yang membaca `t3code-cleaned/packages/contracts/src/rpc.ts` untuk memperbarui `crates/t3-proto/src/generated.rs` dan `schemas/rpc_catalog.json`.

## Menjalankan Server (`t3code-cleaned`)

Server jalan di mesin yang menyimpan repo dan tempat agen bekerja (bisa laptop sendiri, bisa mesin lain lewat Tailscale). Login provider dilakukan di mesin server: `claude` (Claude Code), `codex login`, `kiro-cli login`.

```bash
cd ../t3code-cleaned
vp i
vp run --filter t3 build
node apps/server/dist/bin.mjs serve --no-browser --port 3773
# Server mencetak:  Pairing URL: http://<host>:3773/pair#token=...
```

Untuk akses dari mesin lain lewat Tailscale, jalankan dengan `--host 0.0.0.0` (atau IP Tailscale) dan pakai alamat `100.x.y.z` / `*.ts.net` di Pairing URL.

## Menjalankan Desktop App

```bash
cargo run --release -p t3-ui --bin eggspire-code
```

Pertama kali, buka **Pengaturan**, tempel Pairing URL yang dicetak server, tekan **Hubungkan**. Token disimpan (keyring OS, cadangan `~/.config/eggspire-code/credentials.json` mode 0600) dan dipakai otomatis saat aplikasi dibuka lagi. Tanpa koneksi tersimpan, aplikasi menampilkan data contoh (mode pratinjau) sampai kamu pairing.

Alur harian:

1. **Pengaturan → Proyek**: isi path folder repo di mesin server, **Tambah**.
2. **Providers**: aktifkan Claude / Codex / Kiro (status "Perlu login" berarti jalankan login di mesin server), atau cari & pasang agen dari ACP Registry.
3. **Tugas baru** (`N`): pilih proyek, branch (opsional, default `eggspire/<judul>-xxxxxx`), tulis instruksi, Enter. Server membuat worktree dan menjalankan agen.
4. Saat agen minta izin muncul notifikasi desktop; di thread tekan **Izinkan** (`Y`), **Selalu** (`A`) atau **Tolak** (`N`).
5. **Diff** (`D`): lihat perubahan; **Batalkan turn** (`U`) mengembalikan file ke checkpoint, **Terima dan commit** (`C`) meng-commit worktree.
6. Terminal (`T`) terbuka di worktree thread; Split (`I`) membuka 2 thread berdampingan; `Ctrl K` mencari thread.

Override tanpa pairing (misalnya untuk skrip): `EGGSPIRE_SERVER_URL=... EGGSPIRE_TOKEN=... cargo run -p t3-ui --bin eggspire-code`.

## CLI

```bash
cargo run -p eggspire-code-cli -- pair "http://127.0.0.1:3773/pair#token=..."
cargo run -p eggspire-code-cli -- providers
cargo run -p eggspire-code-cli -- list
cargo run -p eggspire-code-cli -- --help
```

## Menjalankan Semua Test (Unit + Live Server E2E + Headless GPUI UI)

Pastikan `t3code-cleaned` berada di sibling directory `../t3code-cleaned` (sudah di-build) dan Node 24+/26 ada di `PATH`:

```bash
cargo test --workspace
```

- `crates/t3-client/tests/e2e_live_server.rs`: alur Milestone 1 lewat client Rust ke server sungguhan (pairing, 3 agen di 3 worktree, izin, diff, revert satu, commit dua, pesan lanjutan, terminal, restart server + reconnect).
- `crates/t3-ui/tests/live_app_flow.rs`: alur yang sama lewat state aplikasi + jembatan latar (`bridge.rs`), persis seperti tombol di jendela.
- `crates/t3-ui/tests/ui_e2e.rs`: jendela GPUI headless; termasuk mengetik di composer sungguhan, Enter mengirim, tombol izin, dan form tugas baru.
- Agen palsu `crates/t3-client/tests/fake-kiro/kiro-cli` berbicara ACP seperti `kiro-cli acp`, jadi test tidak butuh akun asli.

## Regenerasi Kontrak RPC

```bash
node tools/gen/generate.mjs ../t3code-cleaned
```
