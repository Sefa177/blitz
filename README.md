# Blitz

Fast local file index: name search, duplicate detection, and stats.

Status: v0.1 engine (index, search, duplicates, stats, file ops). No GUI, daemon, or assembly yet. See [ARCHITECTURE.md](ARCHITECTURE.md).

Target platforms: Linux x86_64, Windows x86_64.

## Build

    cargo test
    cargo build --release

## Download

Releases on GitHub include ready-to-run binaries. Rust is not required.

- Windows: `blitz-windows-x86_64.zip` (`blitz.exe`)
- Linux x86_64: `blitz-linux-x86_64.tar.gz` (Ubuntu 22.04 glibc or newer)
- macOS Apple Silicon and Intel: `blitz-macos-universal.tar.gz`

A tag `v*` matching the version in `Cargo.toml` builds and publishes them (`.github/workflows/release.yml`).

## Use

Database defaults to `$XDG_DATA_HOME/blitz/index.db` (or `%APPDATA%\blitz\index.db`). Override with `--db PATH` or `BLITZ_DB`.

    blitz index ~/projects
    blitz search report
    blitz search ab
    blitz dupes
    blitz stats
    blitz mv --yes old.txt new.txt
    blitz rm --yes new.txt

Search uses SQLite FTS5 trigram for queries of 3+ characters and `LIKE` for shorter ones. Symlinks are not followed. A scan that dies before it finishes does not delete files it has not revisited.

`mv` never overwrites. `rm` deletes files only, and only with `--yes`.

License: MIT.
