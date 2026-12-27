# Options

|Option|Meaning|
|---|---|
|`-f`, `--data-file FILE`|read this file; `-` is standard input|
|`-d`, `--directory DIRECTORY`|read all `.csv` files of this [directory](files.md#a-directory); not with `-f`|
|`-m`, `--main-header-file FILENAME`|the file in the directory whose header decides; needs `-d`|
|`--encoding LABEL`|the [encoding](encodings.md) of the input|
|`-l`, `--list`|list the rows instead of one random row|
|`--filter CONDITION...`|list only rows that match every [condition](filtering.md); needs `--list`|
|`-c`, `--columns NAMES`|the [columns](columns.md) to show; the first one by default|
|`--raw`|[only data](output.md#raw-output), one row per line, cells separated by tabs|
|`--headers`|only the column names; not with `--list`, `--filter`, `--columns` or `--raw`|
|`-h`, `--help`|help; `--help` says more than `-h`|
|`-V`, `--version`|the version|

`--filter` takes every word up to the next flag as a condition: `--filter A=1 B=2` is the
same as `--filter A=1 --filter B=2`.
