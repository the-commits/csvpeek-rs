# Encodings

Input is read as UTF-8. A byte order mark for UTF-8 or UTF-16 is recognised and removed.
For anything else, name the encoding:

```console
$ printf 'City\nMalm\366\n' | csvpeek-rs --list --raw --encoding windows-1252
Malmö
```

- Every encoding of the [WHATWG standard](https://encoding.spec.whatwg.org/#names-and-labels)
  works, among them `windows-1251`, `shift_jis`, `euc-kr`, `gbk`, `big5` and `utf-16le`.
- As on the web, `iso-8859-1` and `latin1` mean `windows-1252`.
- A byte order mark wins over `--encoding`.
- UTF-32, UTF-7 and the DOS encodings cp437 and cp850 are not supported.

Bytes that are invalid in the encoding are shown as `�` and do not stop the run. Seeing
that character usually means that `--encoding` is missing:

```console
$ printf 'City\nMalm\366\n' | csvpeek-rs --list --raw
Malm�
```

The output is always UTF-8.
