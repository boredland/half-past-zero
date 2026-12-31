#!/usr/bin/env bash
# How long the first use of effects holds up a match, in both builds, with the driver's shader cache off.
# Set up as for compare.sh: first-use.sh $DIR [rounds]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dir=$1
export MESA_SHADER_CACHE_DISABLE=true
for _ in $(seq "${2:-2}"); do
    for gpu in webgl2 webgpu; do
        "$here/../igpu-only/run.sh" node "$here/bench.mjs" "{\"name\":\"first use, $gpu\",\"gpu\":\"$gpu\",\"site\":\"$dir/site-$gpu/play\",\"args\":\"--spectate|--reveal|--seed|1|--quality|high|--view|battle|--ticks|8900\",\"secs\":25,\"settle\":0}" | tee -a "$dir/first-use.jsonl" || true
    done
done
