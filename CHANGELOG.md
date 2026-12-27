# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows
[Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).

The version number covers the flags, the exit codes and what is written to standard
output. It does not cover the wording of messages on standard error or speed. Before
1.0.0, a breaking change raises the minor number.

## [Unreleased]

Everything here is compared with the published version 0.1.1.

### Added

- `--encoding` reads any encoding of the WHATWG standard, such as `windows-1252`,
  `shift_jis` or `utf-16le`. A byte order mark is detected and takes precedence.
- Input is read as a stream, so `--list --raw` uses the same memory whatever the size
  of the input.

- A [guide](https://the-commits.github.io/csvpeek-rs/) with tested examples. `--help` is
  shorter and lists the exit codes.

### Changed

- **Breaking:** `=` and `!=` compare numbers when the filter value is a number.
  `--filter Zip=01234` now also finds `1234`, and `Year=1990` finds `1990.0`.
- **Breaking:** a cell that is not a number passes only `!=` when the filter value is a
  number. It used to be compared as text.
- **Breaking:** text and column names ignore letter case in every script, for ordering
  too. Only ASCII letters did before, and ordering was case-sensitive.
- **Breaking:** exit code 1 when input was skipped: malformed records and directory files
  that cannot be read. A summary on standard error says how many.
- **Breaking:** a malformed record costs only that record. It used to stop the run, or to
  drop the whole file with `-d`.
- **Breaking:** `-d` uses the header row that most files share, instead of the first
  file's, and also reads files ending in `.CSV`. The progress lines name the headers.
- **Breaking:** spaces around fields and column names are removed.
- **Breaking:** tabs and line breaks inside fields are written as `\t`, `\n` and `\r`, so
  that every record stays on one line.
- **Breaking:** `-f` and `-d` can no longer be combined.
- `NaN`, `inf` and `infinity` are text in filters, not numbers.
- Tabs and line breaks in column names are escaped by `--headers` too.
- An unknown column is an error also when the input has no records.
- Help is written without bold and underlined text.
- `--help` gives exit code 1 when it cannot be written, for example to a full disk.
- The Linux program runs on every distribution. The Windows program is no longer packed
  with UPX, and every archive holds the licences of the software in it.
- Warnings, and errors about columns, are written with `--raw` too.

### Fixed

- Filter values may contain operator characters: `Expr=a>=b` splits at the first operator.
- Integers of up to 38 digits are compared exactly.
- Invalid bytes are shown as U+FFFD instead of stopping the run.
- A reader that closes the pipe early, such as `head`, ends the program normally.

## [0.1.1] - 2026-07-06

### Changed

- The program is split into domain, infrastructure, application and presentation layers.
- Dependencies are updated, among them `rand` 0.9.

## [0.1.0] - 2025-05-21

### Added

- `--list`, or one random row, from a file, a directory or standard input.
- `--filter` with `=`, `!=`, `<`, `>`, `<=` and `>=`, `--columns`, `--headers` and `--raw`.
- `--main-header-file` chooses the headers for a directory.

[Unreleased]: https://github.com/the-commits/csvpeek-rs/compare/0.1.1...develop
[0.1.1]: https://github.com/the-commits/csvpeek-rs/compare/0.1.0...0.1.1
[0.1.0]: https://github.com/the-commits/csvpeek-rs/releases/tag/0.1.0
