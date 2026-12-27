# csvpeek-rs

`csvpeek-rs` lists, filters and samples CSV data from files, directories and standard
input. It knows what a CSV record is, so commas, quotes and line breaks inside a cell are
never mistaken for separators.

```console
$ csvpeek-rs -f songs.csv --list --raw --filter 'Year>=1990' -c Title,Artist
Smells Like Teen Spirit	Nirvana
Wonderwall	Oasis
```

- [Install it](installation.md), then [take the first steps](start.md).
- Look up a flag under [Options](options.md).
- Coming from an older version? Read [Upgrading from 0.1](upgrading.md).

The examples in this guide use the files in
[`docs/examples`](https://github.com/the-commits/csvpeek-rs/tree/develop/docs/examples).
Every one of them is run by the tests of the project.
