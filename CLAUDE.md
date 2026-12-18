# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Rules (strict, never skip)

1. **Red, green, refactor.** Every change starts with a failing test that you run and watch fail. Then make the smallest change that passes it, then refactor with everything green. Report the red run.
2. **Feature tests for every feature.** Feature tests live in `tests/features/`, one module per feature, all in one test binary. Each module:
   - runs the real binary over **all combinations** of the feature's input values, as nested loops over every dimension, checked against an oracle or a reference function written independently of the implementation;
   - asserts how many combinations it ran;
   - contains **at least one error assertion** (exit code and stderr).

   A new option or value is added as a matrix dimension and to the oracle *before* it is implemented.
3. **100% coverage.** `cargo cov` must pass: 100% of lines, regions and functions, with no exclusions and no `#[coverage(off)]`. CI enforces it. Remove unreachable code instead of hiding it. Reach error paths with injected readers and writers (`src/test_support.rs`: `FailOn`, `broken_after`). The unit-test binary must cover the code on its own, because the CLI-run copy of the code is scored separately.
4. **Tooling is cargo first, then `just`.** Use cargo aliases in `.cargo/config.toml`; add a `justfile` only for tasks that chain several commands. No bash wrapper scripts. The existing `compile-all-platforms.sh` stays as it is.
5. Before pushing, run `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.

## Commands

```bash
cargo test --locked                         # all tests
cargo test --locked --test features         # feature matrices (tests/features/)
cargo test --locked --test features reading # one feature module
cargo test --locked --bin csvpeek-rs        # unit tests only
cargo test --locked fold                    # tests whose name contains "fold"
cargo cov                                   # coverage gate (cargo-llvm-cov, 100%); `cargo cov --html` for a report
cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings
./compile-all-platforms.sh                  # release builds via `cross` (Linux, Windows) into releases/
```

`cargo cov` needs `rustup component add llvm-tools-preview` and `cargo install cargo-llvm-cov`.

## Architecture

Binary-only crate (no `lib.rs`) with DDD layers:

- `domain/`: pure rules.
  - `Schema`: headers and caseless column lookup.
  - `FilterCondition`, `Operator::accepts(Ordering)` and `Number`: `i128`, else `f64`.
  - `text`: Unicode canonical caseless matching, which is NFD, then full case fold, then NFD.
  - `selection`: single-pass reservoir sampling with the RNG passed in.
- `infrastructure/`: streaming input.
  - A `Source` is headers plus a lazy `RecordIter`. All input is `Box<dyn Read>`, decoded by `encoding_rs_io` (BOM sniffing, or `--encoding`), parsed with `csv::Trim::All` as `ByteRecord`s and converted lossily to UTF-8.
  - Directory mode reads only the header rows up front. It picks the headers shared by most files (a tie goes to the file that sorts first) unless `-m` is given, then streams records from the matching files.
  - A record with the wrong field count, or a directory file that cannot be read, comes out as a `Skipped` error (kind `Record` or `File`) in the record stream; every other error is fatal. Fields are trimmed, even inside quotes.
  - Progress and warnings go to the injected writers of a `Reporter`.
- `application/`: use cases. These resolve columns, validate filters, apply `matches_all` (AND) and pick a random row.
- `presentation/`:
  - clap `Args` and `parse_filter_arg`, which splits at the first operator from the left and rejects `<>`.
  - `output` builds each line as a `String`, escaping `\t`, `\n` and `\r`.
  - `run::run(args, stdin, stdin_is_terminal, out, err)` holds all orchestration.
  - `exit_code` maps the results to exit statuses.
- `main.rs`: only wiring. It locks a buffered stdout, calls `run`, flushes, and returns `exit_code`.

Behaviour that spans files:

- Memory grows with the output, not the input. Raw mode writes each match as it is found. Numbered mode buffers only the matched lines, because the count is printed first.
- Exit codes:
  - 0: success, including when stdout is closed early (`| head`).
  - 1: an error, or input was skipped: malformed records or unreadable directory files. Each gets a warning, then one summary line per kind on stderr.
  - 2: usage error from clap.
- `--raw` silences only informational stdout lines. Warnings and errors always go to stderr.
- Filters:
  - Every operator derives from one comparison, so `=` is exactly `<=` and `>=`, and `!=` is exactly not `=`.
  - A numeric filter value compares numbers (`1990.0 = 1990`); a non-numeric cell passes only `!=`.
  - A text filter value compares caselessly in any script, for ordering too.
- Input precedence: `-d` or `-f`, which conflict with each other; `-f -` means stdin. Otherwise piped stdin is read, or, when stdin is a terminal, help is printed and the exit code is 1.

## Tests

- `tests/features/`: the feature matrices (`reading`, `filtering`, `directory`, `output`, `encoding`). They use the multi-script fixture in `tests/common/mod.rs`: Chinese, Japanese, Korean, Cyrillic, Greek, Arabic, Hebrew, Thai, Devanagari, Swedish, German, emoji and combining marks. `encoding` round-trips every WHATWG encoding.
- `tests/cli_tests.rs`: the original CLI tests. They assert exact output text, so wording changes break them on purpose.
- Unit tests sit next to the code.

## Release

CI (`.github/workflows/rust.yml`) runs tests, rustfmt and clippy, and the coverage gate. Builds and publishing depend on all three. Pushing a tag `X.Y.Z` (no `v`, no suffix) that equals `version` in `Cargo.toml` creates a draft GitHub release and publishes to crates.io. Versions that are already published are skipped.
