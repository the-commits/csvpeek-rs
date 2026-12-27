# Output

|Flags|Output|
|---|---|
|`--list`|a numbered list with a title and the number of rows|
|`--list --raw`|one line per row and nothing else|
|none|one random row|
|`--raw`|one random row and nothing else|
|`--headers`|the column names, one per line|

## Raw output

`--raw` is made for pipes. Cells are separated by tabs:

```console
$ csvpeek-rs -f songs.csv --list --raw -c Artist | sort | head -n 2
John Lennon
Nirvana
```

A row is always one line. A tab, line feed or carriage return inside a cell is written as
`\t`, `\n` or `\r`:

```console
$ printf 'Note\n"one\ntwo"\n' | csvpeek-rs --list --raw
one\ntwo
```

A backslash that is already in a cell is not escaped, so this cannot always be undone.

## Large files

The input is read as a stream. With `--raw`, memory use does not depend on the size of the
file, and each match is written as it is found. The numbered list shows the number of rows
before the rows, so it keeps the matching rows in memory.

Warnings and errors always go to standard error.
