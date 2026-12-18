# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
cargo build                                   # debug build
cargo test --locked                           # unit + CLI integration tests (what CI runs, plus --verbose --all-features)
cargo test --locked test_parse_filter_arg     # run tests whose name contains the string
cargo test --locked --test cli_tests          # only the integration tests in tests/cli_tests.rs
cargo test --locked --bin csvpeek-rs          # only the in-module unit tests
cargo clippy --all-targets && cargo fmt       # lint / format (not enforced in CI)
cargo run -- -f songs.csv --list -c "Title,Artist" --filter "Year>=1990"
./compile-all-platforms.sh                    # release builds via `cross` for Linux + Windows into releases/ (UPX-packs if available)
```

## Architecture

Binary-only crate (no `lib.rs`), split into DDD layers declared as modules in `src/main.rs`:

- `domain/` – pure types and rules: `Dataset` (headers + `csv::StringRecord`s), `FilterCondition`/`Operator` with `matches()`, random record selection.
- `infrastructure/` – CSV loading from a file, stdin, or a directory. Directory mode reads every `*.csv` (sorted), takes the "main headers" from `--main-header-file` or the first readable file, and merges only files whose headers match exactly; mismatches are warned about and skipped.
- `application/` – use cases: resolve display columns to indices, validate filters against headers, apply filters (AND), format source/filter descriptions.
- `presentation/` – clap `Args` (derive) and `parse_filter_arg`, the value parser for `--filter`.
- `main.rs` – orchestration and **all output printing** (list vs. random mode, `--raw` vs. decorated output). Output formatting lives here, not in the layers.

Behavioural details that span files:

- Column lookup (`Dataset::column_index`) is ASCII case-insensitive; `=`/`!=` filters are case-insensitive. Ordering operators compare as `f64` when both sides parse, otherwise fall back to case-sensitive lexicographic comparison.
- `parse_filter_arg` checks operators in order `!=`, `>=`, `<=`, `=`, `>`, `<`; reorder carefully, since two-char operators must win over their one-char prefixes.
- Input precedence: `-d` > `-f` (`-f -` = stdin) > piped stdin > print help and exit 1 when stdin is a TTY.
- `--raw` suppresses every informational line and the column/filter validation error messages (still exit 1); load errors propagate via `anyhow` regardless. `--headers` skips loading records entirely.
- `--filter` requires `--list`; `--headers` conflicts with `--list`, `--filter`, `--columns`, `--raw` (enforced by clap).
- Integration tests in `tests/cli_tests.rs` assert on exact stdout strings (e.g. `"Reading CSV file: ..."`, `"Number of entries: N"`), so changing message text in `main.rs` breaks them.

## Release

CI (`.github/workflows/rust.yml`) runs tests, then builds Linux/Windows (via `compile-all-platforms.sh` + `cross`) and macOS Intel/ARM natively. Pushing a tag of the form `X.Y.Z` (no `v` prefix, no `-suffix`) creates a draft GitHub release and publishes to crates.io; the tag must equal `version` in `Cargo.toml` or publishing fails. Already-published versions are skipped.
