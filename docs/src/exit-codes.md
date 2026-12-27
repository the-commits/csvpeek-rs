# Damaged input and exit codes

|Exit code|Meaning|
|---|---|
|0|success, also when nothing matched or when the reader closed the pipe early|
|1|an error, or input was skipped and the output is incomplete|
|2|the command line cannot be understood|

A row with the wrong number of cells is skipped with a warning. The other rows are still
read, and the exit code tells scripts that something is missing:

```console
$ csvpeek-rs -f damaged.csv --list --raw
Ada
Cy
Warning: Skipping malformed record in 'damaged.csv' at line 3: found 3 field(s), expected 2.
Error: 1 malformed record(s) skipped; the output is incomplete.
? 1
```

The same goes for a file in a directory that cannot be read. A file that is skipped because
its header differs, or because it is empty, gives a warning but not exit code 1.

Closing the pipe early is not an error:

```console
$ csvpeek-rs -f songs.csv --list --raw | head -n 1
Bohemian Rhapsody
```
