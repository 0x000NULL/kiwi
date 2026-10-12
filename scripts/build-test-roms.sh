#!/bin/sh
# Build Kiwi's own test ROMs (tests/roms, MIT) into tests/roms/bin with its MANIFEST, on Linux
# (scripts/build-test-roms.ps1 is the Windows twin, with the same pins). Needs curl, sha256sum,
# sha1sum, tar, cmake and a C compiler. CI runs it and then checks that bin/ is unchanged.
#   sh scripts/build-test-roms.sh <tests dir>
#
# The assembler is WLA-DX v10.7 (GPL-2.0, a build tool only), built from its release source
# tarball, SHA-256 pinned in scripts/rom-toolchain-pin.txt and cached in <tests dir>/wla-dx-src.
set -eu
DIR="$1"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$DIR"
DIR="$(cd "$DIR" && pwd)"
PIN="$(grep -E '^wla-dx-v10.7.tar.gz ' "$ROOT/scripts/rom-toolchain-pin.txt")"
TGZ="${PIN%% *}"
SHA="${PIN##* }"
WLA="$DIR/wla-dx-src"

if [ -f "$WLA/.kiwi-pin" ] && [ "$(cat "$WLA/.kiwi-pin")" = "$SHA" ] && [ -x "$WLA/build/binaries/wla-huc6280" ]; then
    echo "WLA-DX: cached"
else
    tmp="$(mktemp -d)"
    curl -fsSL --retry 3 -o "$tmp/$TGZ" "https://github.com/vhelin/wla-dx/archive/refs/tags/v10.7.tar.gz"
    echo "$SHA  $tmp/$TGZ" | sha256sum -c --quiet - || { echo "WLA-DX: checksum mismatch" >&2; exit 1; }
    rm -rf "$WLA"
    mkdir -p "$WLA"
    tar -xzf "$tmp/$TGZ" -C "$WLA" --strip-components=1
    rm -rf "$tmp"
    cmake -S "$WLA" -B "$WLA/build" -DCMAKE_BUILD_TYPE=Release -DGDB_DEBUGGING=OFF >/dev/null
    cmake --build "$WLA/build" --target wla-huc6280 wlalink -j 4 >/dev/null
    echo "$SHA" > "$WLA/.kiwi-pin"
    echo "WLA-DX: v10.7"
fi
ASM="$WLA/build/binaries/wla-huc6280"
LINK="$WLA/build/binaries/wlalink"

ROMS="$ROOT/tests/roms"
mkdir -p "$ROMS/bin"
for d in "$ROMS"/*/; do
    name="$(basename "$d")"
    case "$name" in bin|common) continue ;; esac
    [ -f "$d/$name.s" ] || continue
    mkdir -p "$d/build"
    (
        cd "$d"
        "$ASM" -q -o "build/$name.o" "$name.s"
        printf '[objects]\nbuild/%s.o\n' "$name" > build/linkfile
        "$LINK" -r build/linkfile "../bin/$name.pce" >/dev/null
    )
    echo "built $name.pce"
done

# MANIFEST: the SHA-1 of every source (paths relative to tests/roms, sorted), then of every ROM.
(
    cd "$ROMS"
    find . -type f ! -path './bin/*' ! -path '*/build/*' | sed 's#^\./##' | LC_ALL=C sort | xargs sha1sum
    find bin -name '*.pce' | LC_ALL=C sort | xargs sha1sum
) > "$ROMS/bin/MANIFEST"
cat "$ROMS/bin/MANIFEST"
