#!/usr/bin/env bash
# The M8 speed gate: `kiwi --bench` on each exit title, best of two runs. Each row runs from
# power-on (blank backup RAM: `--bench` never reads the data folder's .brm) to a fixed frame with
# its input script and must end on the expected frame hash (the core is deterministic, so the
# hash is the same on every machine). Gate, per title, on the better of its two runs:
# p99 <= 16.7 ms (the 99th percentile frame time over frames 61..N) and fps >= the PC Engine's
# 60.05 (262 lines of 1365 master clocks). worst and worst60 are reported, not gated.
#
#   scripts/bench-m8.sh ROMS      # ROMS: the folder holding the exit HuCards (KIWI_ROMS)
#
# It builds the shipped profile first (`--profile dist`: fat LTO, one codegen unit, as
# release.yml does). Never judge speed under `--release`.
set -euo pipefail
roms="${1:?usage: scripts/bench-m8.sh ROMS}"
cd "$(dirname "$0")/.."
cargo build --profile dist -p kiwi-frontend
kiwi=target/dist/kiwi
[ -x "$kiwi" ] || kiwi=target/dist/kiwi.exe

# frames | input script ("-" for none) | HuCard | expected hash | what is on screen at the end
rows=(
  "3000|-|Bonk's Adventure (USA).pce|1202fa3f22ebc729|Bonk's Adventure: 50 s from power-on, no input (title and demo)"
  "3000|-|Blazing Lazers (USA).pce|55eb6db04fe7f390|Blazing Lazers: 50 s from power-on, no input (title and demo)"
  "3000|-|R-Type (USA).pce|a4d08e4e2e65026f|R-Type: 50 s from power-on, no input (title and demo)"
  "3000|-|Street Fighter II' - Champion Edition (Japan).pce|6a61d9d8b4a7dcba|SF2'CE: 50 s from power-on, no input (title and demo)"
  "11400|tests/inputs/neutopia-slot-save.toml|Neutopia (USA).pce|9e812ab866cdf5d5|Neutopia: the scripted walk and the save to the backup RAM"
  "3000|-|Splatterhouse (USA).pce|c0dcca3df6828183|Splatterhouse: 50 s from power-on, no input (title and demo)"
)

fail=0
for row in "${rows[@]}"; do
  IFS='|' read -r frames input card want what <<<"$row"
  args=(--bench "$frames")
  [ "$input" = "-" ] || args+=(--input "$input")
  best_p99=""
  best_fps=""
  for run in 1 2; do
    line=$("$kiwi" "${args[@]}" "$roms/$card")
    echo "run $run: $line"
    got=${line##*hash=}
    if [ "$got" != "$want" ]; then
      echo "  HASH MISMATCH ($what): got $got, want $want"
      fail=1
    fi
    p99=$(sed -n 's/.* p99=\([0-9.]*\)ms.*/\1/p' <<<"$line")
    fps=$(sed -n 's/.* fps=\([0-9.]*\) .*/\1/p' <<<"$line")
    if [ -z "$best_p99" ] || awk -v a="$p99" -v b="$best_p99" 'BEGIN { exit !(a < b) }'; then
      best_p99=$p99
      best_fps=$fps
    fi
  done
  if awk -v p="$best_p99" -v f="$best_fps" 'BEGIN { exit !(p <= 16.7 && f >= 60.05) }'; then
    echo "  PASS  $what: p99 ${best_p99}ms, ${best_fps} fps"
  else
    echo "  FAIL  $what: p99 ${best_p99}ms, ${best_fps} fps (gate: p99 <= 16.7ms, fps >= 60.05)"
    fail=1
  fi
done
exit $fail
