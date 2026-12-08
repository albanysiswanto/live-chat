#!/usr/bin/env bash
#
# Guard against shipping artefacts that need a newer glibc than the oldest
# supported distribution.
#
# Background: v0.2.0-3 was built on GitHub's `ubuntu-latest` image, which had
# moved to glibc 2.43. The resulting binary referenced `GLIBC_2.43`, so the
# `.deb` declared `libc6 (>= 2.43)` and could not be installed on Linux Mint
# 22.3 (glibc 2.39):
#
#   live-chat : Depends: libc6 (>= 2.43) but 2.39-0ubuntu8.12 is to be installed
#
# Usage:
#   scripts/check-glibc-floor.sh <max-glibc> <binary-or-deb>...
#
# The comparison is numeric (2.9 < 2.35), so it works for any future value.

set -euo pipefail

if [ "$#" -lt 2 ]; then
    echo "usage: $0 <max-glibc> <binary-or-deb>..." >&2
    exit 2
fi

max="$1"
shift

# GNU sort -V understands dotted versions; the last line is the greatest one.
highest() {
    printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1
}

status=0

for artefact in "$@"; do
    if [ ! -f "$artefact" ]; then
        echo "error: $artefact does not exist" >&2
        status=1
        continue
    fi

    case "$artefact" in
        *.deb)
            # Trust the metadata that apt acts on.
            required="$(dpkg-deb -f "$artefact" Depends \
                | tr ',' '\n' \
                | sed -n 's/.*libc6 (>= \([0-9.]*\)).*/\1/p' | head -n 1)"
            if [ -z "$required" ]; then
                echo "error: $artefact has no libc6 dependency" >&2
                status=1
                continue
            fi
            ;;
        *)
            required="$(objdump -T "$artefact" \
                | grep -o 'GLIBC_[0-9][0-9.]*' \
                | sed 's/^GLIBC_//' | sort -uV | tail -n 1)"
            if [ -z "$required" ]; then
                echo "error: $artefact has no versioned glibc symbols" >&2
                status=1
                continue
            fi
            ;;
    esac

    if [ "$(highest "$max" "$required")" = "$max" ]; then
        echo "ok: $artefact needs glibc <= $required (limit $max)"
    else
        echo "error: $artefact needs glibc $required, but the limit is $max" >&2
        status=1
    fi
done

exit "$status"
