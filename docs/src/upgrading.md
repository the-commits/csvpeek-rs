# Upgrading from 0.1

Every flag of 0.1.1 still works. These answers have changed:

|Change|What to do|
|---|---|
|`=` and `!=` compare numbers when the value is a number: `Zip=01234` also finds `1234`|check filters on codes with leading zeros|
|A cell that is not a number passes only `!=` when the value is a number|–|
|Text and column names ignore letter case in every script, for ordering too|–|
|A row with the wrong number of cells is skipped, with exit code 1; it used to stop the run|check the exit code if every row matters|
|With `-d`, the header that most files share decides, not the one of the first file|name the file with `-m`|
|With `-d`, `.CSV` files are read too|move files that should not be read|
|With `-d`, a file that cannot be read gives exit code 1|–|
|Spaces around cells and column names are removed|–|
|Tabs and line breaks inside cells are written as `\t`, `\n` and `\r`|replace them after reading|
|`-f` and `-d` together are refused|use one of them|
|An unknown column is an error also when there are no rows|–|
|Warnings are written with `--raw` too, on standard error|add `2>/dev/null` to hide them|

The [changelog](https://github.com/the-commits/csvpeek-rs/blob/develop/CHANGELOG.md) has
the complete list.
