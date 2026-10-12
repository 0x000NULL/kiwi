#!/bin/sh
# Fetch the public test data into a tests directory (CI; scripts/fetch-tests.ps1 is the Windows
# twin, with the same pins). Needs git.
#   sh scripts/fetch-tests.sh <tests dir>
#
# - SingleStepTests/65x02 (MIT) at scripts/sst-pin.txt: only rockwell65c02/v1 (the 65C02 with the
#   Rockwell bit instructions, the HuC6280's base; about 1 GB), a sparse checkout into
#   <tests dir>/65x02. kiwi-test/tests/singlestep.rs reads it.
set -eu
DIR="$1"
mkdir -p "$DIR"
SST="$(head -n1 "$(dirname "$0")/sst-pin.txt")"
if [ "$(git -C "$DIR/65x02" rev-parse -q --verify HEAD 2>/dev/null)" != "$SST" ]; then
    rm -rf "$DIR/65x02"
    git init -q "$DIR/65x02"
    git -C "$DIR/65x02" remote add origin https://github.com/SingleStepTests/65x02.git
    git -C "$DIR/65x02" sparse-checkout set rockwell65c02/v1
    git -C "$DIR/65x02" fetch -q --depth 1 --filter=blob:none origin "$SST"
    git -C "$DIR/65x02" checkout -q FETCH_HEAD
    echo "65x02 SST: $SST"
else
    echo "65x02 SST: cached"
fi
