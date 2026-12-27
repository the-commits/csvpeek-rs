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
  - A `Source` is headers, the input already lost (`skipped`) and a lazy `RecordIter`. All input is `Box<dyn Read>`, decoded by `encoding_rs_io` (BOM sniffing, or `--encoding`), parsed with `csv::Trim::All` as `ByteRecord`s and converted lossily to UTF-8.
  - Directory mode reads only the header rows up front. It picks the headers shared by most files (a tie goes to the file that sorts first) unless `-m` is given, then streams records from the matching files.
  - A record with the wrong field count comes out as a `Skipped` error (kind `Record`) in the record stream. A directory file that cannot be read is a `Skipped` (kind `File`) in `Source::skipped`, or in the stream if it vanishes after the header scan. Files found unreadable during the header scan are reported in every mode, `--headers` too; malformed records and files that vanish later only when records are read. Every other error is fatal. Fields are trimmed, even inside quotes.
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
  - A numeric filter value compares numbers (`1990.0 = 1990`); a non-numeric cell passes only `!=`. A number needs a digit, so `NaN`, `inf` and `infinity` are text.
  - A text filter value compares caselessly in any script, for ordering too.
- Input precedence: `-d` or `-f`, which conflict with each other; `-f -` means stdin. Otherwise piped stdin is read, or, when stdin is a terminal, help is printed and the exit code is 1.
- Stdout is buffered: flush it before anything that blocks on the terminal (the `-f -` prompt) or must be ordered against stderr (help, then the error).
- `--encoding` refuses labels of the WHATWG `replacement` encoding (e.g. `iso-2022-kr`), which would turn all input into one U+FFFD.

## Tests

- `tests/features/`: the feature matrices (`reading`, `filtering`, `directory`, `output`, `encoding`). All but `directory` use the multi-script fixture in `tests/common/mod.rs`: Chinese, Japanese, Korean, Cyrillic, Greek, Arabic, Hebrew, Thai, Devanagari, Swedish, German, emoji and combining marks. `encoding` round-trips every WHATWG encoding.
- `tests/cli_tests.rs`: the original CLI tests. They assert exact output text, so wording changes break them on purpose.
- Unit tests sit next to the code.

## Versions

The project follows [Semantic Versioning 2.0.0](https://semver.org/).

- The public interface is the flags, the exit codes and standard output. The wording on stderr, speed and any library API are not part of it.
- Before 1.0.0, a breaking change or a new feature raises MINOR and a compatible fix raises PATCH. From 1.0.0, a breaking change raises MAJOR.
- `version` in `Cargo.toml` is the only source. Between releases it is the next version with the suffix `-dev`, which is never tagged or published.
- Every pull request adds its user-visible changes to `[Unreleased]` in `CHANGELOG.md`, compared with the last *published* version.
- `tests/version.rs` checks that `Cargo.toml`, `Cargo.lock` and the changelog agree.
- A published version never changes. A mistake is fixed in a new version.

## Branches and release

- `feature/...` goes to `develop` as a squash commit. `develop` goes to `main` as a merge commit. `main` holds only what is released.
- There is no beta step: a version is released when it is finished and green, and the owner has said yes to the tag.
- A hotfix branches from `main`, sets the next PATCH version itself, is tagged on `main` and is then merged into `develop`.
- The release pull request removes `-dev` and dates the changelog. The first pull request after a release sets the next `-dev`.
- Tags are annotated and signed: `X.Y.Z`, no `v`. The GitHub release has the same title.

CI (`.github/workflows/rust.yml`) runs tests, rustfmt and clippy, and the coverage gate. Builds and publishing depend on all three. A tag that equals `version` in `Cargo.toml` creates a draft GitHub release and publishes to crates.io. A version that the crates.io index already lists is skipped.
