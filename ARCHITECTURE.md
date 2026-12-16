# Architecture

Planned design. Only the `core` and `cli` scaffold exists.

## Components

    gui (egui) ----\
    cli ------------> core (Rust) --> SQLite
    daemon (Go) --> `blitz serve --stdio`
                     core --> asm (NASM, optional)

One engine. GUI and CLI link `core` directly. The daemon never touches the DB.

## Layout

A directory is created in the phase that fills it.

    crates/core     index, search, dupes, stats, fileops, db   (phase 2-5)
    crates/cli      `blitz` binary                             (phase 1)
    crates/asm      .asm, build.rs, Rust fallbacks             (phase 6)
    crates/gui      desktop app                                (phase 8)
    daemon/         Go service                                 (phase 7)
    crates/*/tests  integration tests
    crates/*/benches
    docs/ipc.md     protocol                                   (phase 7)
    .github/workflows/                                         (phase 11)

## Rust <-> NASM

- Declared `extern "sysv64"`, so one .asm serves ELF64 and Win64 objects.
- Leaf functions, no stack use.
- `is_x86_feature_detected!` picks the path; Rust fallback always exists.
- Candidate: ASCII case-folded substring search. Delete it unless it beats `memchr`.
- Hashing stays in the `blake3` crate, which already uses SIMD.

## Go <-> Rust

- No cgo, no FFI. Go spawns `blitz serve --stdio`.
- One JSON object per line: `{"v":1,"id":7,"method":"search","params":{}}`.
- Replies carry the same `id` and either `result` or `error`.
- Local clients: Unix socket (mode 0600) or Windows named pipe (current user only).
  No TCP.
- Not part of v0.1.0.

## GUI

egui/eframe with `egui_extras` virtualized table. Pure Rust, Linux and Windows,
dark and light themes built in. Indexing runs on a worker thread; results arrive
over a channel.

## Database

SQLite through `rusqlite` (`bundled`).

- WAL mode: search keeps working while indexing writes.
- Batched transactions; `PRAGMA user_version` holds the schema version.
- Paths stored as BLOB (names need not be UTF-8); lossy TEXT name for search.
- FTS5 `trigram` for substring search; queries under 3 characters use `LIKE`.
- Each scan has a generation id. Unseen rows are deleted only after a scan of
  that subtree completes, so an interrupted or unreadable scan loses nothing.
- Incremental: compare size and mtime.

## Engine

- Traversal: `ignore` parallel walker with all ignore filters off; no symlink
  following.
- Duplicates: size, then hash of first 64 KiB, then full BLAKE3, streamed.
- File operations: build a plan, preview, confirm, execute. Never overwrite.

## Builds

| Target | Runner | Note |
|---|---|---|
| x86_64-unknown-linux-gnu | ubuntu-22.04 | older glibc runs on more distros |
| x86_64-pc-windows-msvc | windows-latest | NASM installed in the job |

## release.yml

1. Trigger: tags `v*`. Default permission `contents: read`.
2. Fail if the tag differs from the Cargo version.
3. Matrix: test, build `--locked`, package (.tar.gz, .zip).
4. `release` job `needs` every build, has `contents: write`, writes SHA256SUMS,
   runs `gh release create`.
5. Actions pinned by commit SHA.

## Tests

- Unit tests beside code; integration tests on temporary directories.
- Cases: empty dirs, large files, Unicode and spaces, permission denied,
  symlinks, delete, rename, killed mid-index.
- CI runs on Linux and Windows.
