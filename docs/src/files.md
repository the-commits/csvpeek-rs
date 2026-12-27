# Files and directories

## Standard input

Without `-f` and `-d`, the program reads what is piped into it. `-f -` says so explicitly.

```console
$ head -n 2 songs.csv | csvpeek-rs --list --raw
Bohemian Rhapsody
$ head -n 2 songs.csv | csvpeek-rs -f - --list --raw
Bohemian Rhapsody
```

## A directory

`-d` reads all `.csv` files of a directory as one, in the order of their names. The case
of the letters in `.csv` does not matter. Subdirectories are not read.

```console
$ csvpeek-rs -d collection --list --raw --filter Year=1997
Jóga
747
Warning: Headers in file 'collection/notes.csv' do not match main headers. Skipping records from this file.
```

The files must have the same header, with the same letter case and order. The header that
most files share decides; on a tie, the one of the file that comes first. Other files are
skipped with a warning.

`-m` names the file whose header decides instead:

```console
$ csvpeek-rs -d collection -m notes.csv --list --raw
Buy more records
Warning: Headers in file 'collection/bjork.csv' do not match main headers. Skipping records from this file.
Warning: Headers in file 'collection/kent.csv' do not match main headers. Skipping records from this file.
```
