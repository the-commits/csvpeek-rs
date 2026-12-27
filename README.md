# csvpeek-rs

List, filter and sample CSV data from files, directories and standard input. It knows what
a CSV record is, compares numbers as numbers, ignores letter case in every script and reads
large files as a stream.

**[Guide](https://the-commits.github.io/csvpeek-rs/)** ·
[Changelog](https://github.com/the-commits/csvpeek-rs/blob/main/CHANGELOG.md)

## Install

```sh,ignore
cargo install --locked csvpeek-rs
```

Or download a program for Linux, Windows or macOS from the
[releases](https://github.com/the-commits/csvpeek-rs/releases).

## Quick start

Which columns are there?

```console
$ csvpeek-rs -f songs.csv --headers
Title
Artist
Year
Genre
Rating
```

Which songs are from the nineties or later?

```console
$ csvpeek-rs -f songs.csv --list --filter 'Year>=1990' -c Title,Year
Reading CSV file: songs.csv
List from file 'songs.csv' (displaying column(s): Title, Year) filtered where Year >= '1990'
Number of entries: 2
1. Smells Like Teen Spirit	1991
2. Wonderwall	1995
```

The same for a pipe, without titles and numbers:

```console
$ cat songs.csv | csvpeek-rs --list --raw --filter 'Year>=1990' | sort -r
Wonderwall
Smells Like Teen Spirit
```

## Options

|Option|Meaning|
|---|---|
|`-f FILE`|read a file; `-` or nothing is standard input|
|`-d DIRECTORY`|read all `.csv` files with the same header|
|`-l`, `--list`|list rows; without it you get one random row|
|`--filter 'COLUMN>=VALUE'`|`=`, `!=`, `<`, `<=`, `>`, `>=`; repeat it for AND|
|`-c NAMES`|the columns to show|
|`--raw`|only data, cells separated by tabs|
|`--headers`|only the column names|
|`--encoding LABEL`|for example `windows-1252`|

`csvpeek-rs --help` and the
[guide](https://the-commits.github.io/csvpeek-rs/options.html) have the details.

Exit codes: 0 for success, 1 for an error or skipped input, 2 for a wrong command line.

## Licence

[GPL-3.0-only](https://github.com/the-commits/csvpeek-rs/blob/main/LICENSE)
