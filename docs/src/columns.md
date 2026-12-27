# Columns

`-c` chooses the columns and their order. Separate the names with commas or repeat the
flag. Without `-c` you get the first column.

```console
$ csvpeek-rs -f songs.csv --list --raw -c Year,Title --filter Genre=Pop
1971	Imagine
$ csvpeek-rs -f songs.csv --list --raw -c Year -c Title --filter Genre=Pop
1971	Imagine
```

Names are compared like [text in filters](filtering.md#text): letter case does not matter.
Spaces around a name are ignored, both in the file and on the command line.

An unknown name is an error that shows the names there are:

```console
$ csvpeek-rs -f songs.csv --list --raw -c Album
Error: Specified display column 'Album' not found in CSV headers: ["Title", "Artist", "Year", "Genre", "Rating"]
? 1
```
