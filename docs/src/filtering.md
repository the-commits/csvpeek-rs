# Filtering

`--filter` takes a column, an operator and a value. It is used together with `--list`.

|Operator|Selects rows where the cell is|
|---|---|
|`=`|equal to the value|
|`!=`|not equal to the value|
|`<`, `<=`|less than, or at most, the value|
|`>`, `>=`|greater than, or at least, the value|

Write filters in single quotes. Without them the shell takes `>` as a request to write to
a file. In `cmd.exe` on Windows, use double quotes.

Several filters must all hold:

```console
$ csvpeek-rs -f songs.csv --list --raw --filter 'Rating>=4' --filter 'Year<1975'
Hey Jude
Imagine
```

## Numbers

When the value is a number, cells are compared as numbers, so `1990` equals `1990.0`.
A cell that is not a number passes only `!=`.

```console
$ csvpeek-rs -f cities.csv --list --raw --filter Zip=1234
Lund
Oslo
$ csvpeek-rs -f cities.csv --list --raw --filter 'Zip!=1234'
Rome
```

As the first example shows, leading zeros do not count. `NaN` and `inf` are words, not
numbers. Dates written as `2026-12-31` are text, and sort correctly as text.

## Text

Any other value is compared as text, without regard to letter case in any script:

```console
$ csvpeek-rs -f songs.csv --list --raw --filter 'artist=NIRVANA'
Smells Like Teen Spirit
```

- `straße` equals `STRASSE`, and an `é` equals an `e` followed by a combining accent.
- Text is ordered by its characters, not by the rules of a language. An accented letter
  sorts right after its base letter: `å` comes after `a` and before `b`.
- An empty cell comes before everything else.

## Operators inside a value

The first operator splits the filter. Whatever follows belongs to the value, so
`Expr=a>=b` looks for the text `a>=b`. The operator `<>` is refused:

```console
$ csvpeek-rs -f songs.csv --list --filter 'Genre<>Rock'
error: invalid value 'Genre<>Rock' for '--filter [<CONDITION>...]': Invalid filter 'Genre<>Rock': '<>' is not an operator; use != for 'not equal'.

For more information, try '--help'.
? 2
```
