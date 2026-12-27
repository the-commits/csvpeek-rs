# Tasks that are more than one cargo command. `just` lists them.
# Tests, coverage and lints are cargo commands: see CLAUDE.md.

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["bash", "-euo", "pipefail", "-c"]

package := "csvpeek-rs"
index_url := "https://index.crates.io/cs/vp/csvpeek-rs"
crate_url := "https://static.crates.io/crates/csvpeek-rs"
# The files of a release go here.
dist := "dist"
# Addresses that may appear in published files.
allowed_addresses := "noreply@github.com"

[private]
default:
    @just --list --unsorted

# The version in Cargo.toml.
version:
    @cargo metadata --locked --no-deps --format-version 1 | jq -r '.packages[0].version'

# The changelog section of a version. A version without one is an error.
notes version:
    @awk -v head="## [{{ version }}] " 'index($0, "## ") == 1 || /^\[.*\]: / { on = index($0, head) == 1; next } on { if (/./) found = 1; if (found) print } END { exit !found }' CHANGELOG.md

# Whether crates.io has a version: true or false. A failed lookup is an error.
published version:
    @curl --fail --silent --show-error --retry 5 "{{ index_url }}" | jq --slurp --arg version "{{ version }}" 'any(.vers == $version)'

# Checks that the version is ready to be released.
check-version:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(just version)
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "$version has a suffix"; exit 1; }
    newest=$(grep -m1 -oE '^## \[[0-9][^]]*\]' CHANGELOG.md | tr -d '#[] ')
    [ "$newest" = "$version" ] || { echo "The newest version in CHANGELOG.md is $newest, not $version"; exit 1; }
    just notes "$version" > /dev/null
    for field in homepage documentation; do
        cargo metadata --locked --no-deps --format-version 1 | jq -e ".packages[0].$field" > /dev/null || { echo "$field is not set"; exit 1; }
    done

# Checks that a tag is annotated, signed, on main and equal to the version.
check-tag tag:
    #!/usr/bin/env bash
    set -euo pipefail
    [ "{{ tag }}" = "$(just version)" ] || { echo "The tag is {{ tag }}, the version is $(just version)"; exit 1; }
    [ "$(git cat-file -t "refs/tags/{{ tag }}")" = tag ] || { echo "The tag is not annotated"; exit 1; }
    git cat-file tag "refs/tags/{{ tag }}" | grep -qE '^-----BEGIN (PGP|SSH) SIGNATURE-----$' || { echo "The tag is not signed"; exit 1; }
    git merge-base --is-ancestor "refs/tags/{{ tag }}^{commit}" origin/main || { echo "The tag is not on main"; exit 1; }

# Builds, tries and packs the program for one target, with its licences.
pack target name:
    #!/usr/bin/env bash
    set -euo pipefail
    # Paths of the machine that builds would otherwise end up in the program.
    native() { if command -v cygpath > /dev/null; then cygpath -w "$1"; else printf '%s' "$1"; fi; }
    cargo_home=$(native "${CARGO_HOME:-$HOME/.cargo}")
    checkout=$(native "$PWD")
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo"$'\x1f'"--remap-path-prefix=$checkout=/src"
    cargo build --release --locked --bins --target "{{ target }}"
    program="target/{{ target }}/release/{{ package }}"
    case "{{ target }}" in *-windows-*) program="$program.exe" ;; esac
    [ "$("$program" --version | tr -d '\r')" = "{{ package }} $(just version)" ]
    [ "$(printf 'A,B\n1,å\n' | "$program" --list --raw -c B)" = å ]

    folder="{{ package }}-$(just version)-{{ name }}"
    staging=$(mktemp -d)
    mkdir -p "$staging/$folder" "{{ dist }}"
    cp "$program" README.md LICENSE CHANGELOG.md "$staging/$folder/"
    cargo about generate --locked --fail about.hbs --output-file "$staging/$folder/THIRD-PARTY-LICENSES.txt"
    just check-traces "$staging/$folder"
    archive="$PWD/{{ dist }}/$folder"
    cd "$staging"
    # The archive must not name the user who built it.
    if tar --version | grep -q GNU; then owner=(--owner=0 --group=0 --numeric-owner)
    else owner=(--uid 0 --gid 0 --uname "" --gname ""); fi
    case "{{ name }}" in
        windows-*) 7z a -bso0 "$archive.zip" "$folder" ;;
        *) tar -czf "$archive.tar.gz" "${owner[@]}" "$folder" ;;
    esac

# Fails if files hold an e-mail address or the path of a home directory.
check-traces path:
    #!/usr/bin/env bash
    set -euo pipefail
    found=0
    # The licences name their authors, and must.
    if grep -raoEn --exclude='THIRD-PARTY-LICENSES.txt' '[A-Za-z0-9._%+-]{2,}@[A-Za-z0-9-]{2,}(\.[A-Za-z0-9-]+)*\.[a-z]{2,}' "{{ path }}" | grep -vF "{{ allowed_addresses }}"; then found=1; fi
    if grep -raoEn '(/home/|/Users/|[A-Za-z]:\\+Users\\+)[A-Za-z0-9._-]+' "{{ path }}"; then found=1; fi
    [ "$found" = 0 ] || { echo "Personal traces in {{ path }}"; exit 1; }

# Checks the files that go to crates.io for personal traces.
check-package:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo package --locked --no-verify --quiet
    staging=$(mktemp -d)
    tar -xzf "target/package/{{ package }}-$(just version).crate" -C "$staging"
    just check-traces "$staging"

# Writes SHA256SUMS for the packed files and checks that all of them are there.
sums:
    #!/usr/bin/env bash
    set -euo pipefail
    cd "{{ dist }}"
    prefix="{{ package }}-$(just version)"
    sha256sum "$prefix"-{linux-x86_64,macos-aarch64,macos-x86_64}.tar.gz "$prefix-windows-x86_64.zip" > SHA256SUMS
    cat SHA256SUMS

# Uploads the version to crates.io, or checks that the published one is this commit.
publish:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(just version)
    # The index may lag behind an upload by some minutes.
    wait_for_index() {
        for _ in {1..40}; do
            [ "$(just published "$version")" = true ] && return
            sleep 20
        done
        echo "crates.io does not list $version"; exit 1
    }
    same_commit() {
        published=$(curl --fail --silent --show-error --retry 5 "{{ crate_url }}/{{ package }}-$version.crate" \
            | tar -xzO "{{ package }}-$version/.cargo_vcs_info.json" | jq -r .git.sha1)
        [ "$published" = "$(git rev-parse HEAD)" ] || { echo "$version was published from $published"; exit 1; }
        echo "$version is published from this commit"
    }
    # A second run of the job finds the version there. An upload that is refused may
    # also mean that it is there already.
    if [ "$(just published "$version")" = false ]; then
        cargo publish --locked --no-verify || echo "The upload failed. Looking for the version."
        wait_for_index
    fi
    same_commit

# Builds the guide, with the API pages under api/, into target/site.
site:
    mdbook build docs
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --lib --no-deps --document-private-items
    cp -r target/doc target/site/api
    printf '<!doctype html><meta charset="utf-8"><title>API</title><meta http-equiv="refresh" content="0; url=csvpeek_rs/index.html"><a href="csvpeek_rs/index.html">API</a>\n' > target/site/api/index.html
    just check-traces target/site

# Writes the input files of `bench`, each of about `megabytes` MB, unless they exist.
bench-data megabytes="40":
    #!/usr/bin/env bash
    set -euo pipefail
    folder="target/bench/{{ megabytes }}"
    [ -e "$folder/done" ] && exit
    mkdir -p "$folder/many"
    # One line per kind of file: name, header, and the row that awk prints for number i.
    generate() {
        awk -v limit="$(({{ megabytes }} * 1000000))" -v header="$2" '
            BEGIN {
                split("Queen,ABBA,Kent,Björk,Miles Davis,The Beatles,Robyn,Sigur Rós", artist, ",")
                print header
                for (i = 1; size < limit; i++) {
                    a = artist[i * 7919 % 8 + 1]; year = 1950 + i * 104729 % 75
                    '"$3"'
                    size += length(row) + 1; print row
                }
            }' > "$folder/$1"
    }
    generate narrow.csv Title,Artist,Year 'row = "Song " i "," a "," year' &
    generate quoted.csv Title,Artist,Note 'row = "\"Song, " i "\",\"" a "\",\"said \"\"" year "\"\"\""' &
    generate wide.csv "$(printf 'C%s,' {1..49})Year" 'row = i; for (c = 2; c < 50; c++) row = row "," i % c; row = row "," year' &
    generate script.csv Название,Artist,Year 'row = "Песня " i " 夜に駆ける," a "," year' &
    wait
    iconv -f UTF-8 -t WINDOWS-1252 "$folder/narrow.csv" > "$folder/latin.csv"
    split --lines=2000 --additional-suffix=.csv "$folder/narrow.csv" "$folder/many/part-"
    for file in "$folder"/many/*.csv; do
        [ "$(head -c 5 "$file")" = Title ] || sed -i '1i Title,Artist,Year' "$file"
    done
    touch "$folder/done"

# Compares speed and memory with another build of the program, after comparing the
# output. Needs hyperfine 2.
bench other megabytes="40" runs="3": (bench-data megabytes)
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --release --locked --quiet
    new="$PWD/target/release/{{ package }}"; old=$(realpath "{{ other }}")
    cd "target/bench/{{ megabytes }}"
    # Every command must print the same in both, or the times say nothing.
    while read -r name arguments; do
        [ "$(eval "$old $arguments" 2> /dev/null | sha256sum)" = "$(eval "$new $arguments" 2> /dev/null | sha256sum)" ] \
            || { echo "$name: the output differs"; exit 1; }
        hyperfine --shell=none --warmup 1 --runs "{{ runs }}" --export-json "$name.json" \
            "$old $arguments" "$new $arguments" > /dev/null 2>&1
        jq -r --arg name "$name" '
            def median: sort | .[length / 2 | floor];
            .results | map({
                time: ([.measurements[].time_wall_clock.value] | median * 1000 | round),
                memory: ([.measurements[].memory_peak_resident.value] | max / 1048576 | ceil)
            }) | "\($name)\t\(.[0].time) ms\t\(.[1].time) ms\t\(.[0].time / .[1].time * 100 | round / 100)x\t\(.[0].memory) MiB\t\(.[1].memory) MiB"
        ' "$name.json"
    done <<'COMMANDS' | column -t -s $'\t' -N "command,other,this,speedup,other memory,this memory"
    text-filter     -f narrow.csv --list --raw --filter Artist=Queen
    number-filter   -f narrow.csv --list --raw --filter Year>=2015
    two-filters     -f narrow.csv --list --raw --filter Artist=Queen --filter Year>=2015
    all-rows        -f narrow.csv --list --raw -c Title,Artist,Year
    numbered        -f narrow.csv --list --filter Artist=Kent
    quoted          -f quoted.csv --list --raw --filter Artist=Queen
    wide            -f wide.csv --list --raw --filter Year=1990 -c C1,C40
    other-script    -f script.csv --list --raw --filter Artist=Björk
    many-files      -d many --list --raw --filter Artist=Queen
    COMMANDS
