# Getting started

The first row of the input is always the header. See which columns there are:

```console
$ csvpeek-rs -f songs.csv --headers
Title
Artist
Year
Genre
Rating
```

List the first column:

```console
$ csvpeek-rs -f songs.csv --list
Reading CSV file: songs.csv
List from file 'songs.csv' (displaying column(s): Title)
Number of entries: 5
1. Bohemian Rhapsody
2. Hey Jude
3. Imagine
4. Smells Like Teen Spirit
5. Wonderwall
```

Choose [columns](columns.md) with `-c` and rows with a [filter](filtering.md):

```console
$ csvpeek-rs -f songs.csv --list --filter Genre=Rock -c Title,Year
Reading CSV file: songs.csv
List from file 'songs.csv' (displaying column(s): Title, Year) filtered where Genre = 'Rock'
Number of entries: 2
1. Bohemian Rhapsody	1975
2. Hey Jude	1968
```

Without `--list` you get one random row:

```console
$ csvpeek-rs -f songs.csv
Reading CSV file: songs.csv
Random entry (from column(s) 'Title' in file 'songs.csv'): [..]
```

Add `--raw` for output that other programs can read. More about that under
[Output](output.md).
