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
