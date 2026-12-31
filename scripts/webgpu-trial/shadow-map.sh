#!/usr/bin/env bash
# What a finer shadow map costs the WebGL 2 build in the big battle, turn by turn: 2048 as now, and 4096.
# Set up as for compare.sh: shadow-map.sh $DIR [rounds]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dir=$1 log=$1/shadow-map.jsonl
for _ in $(seq "${2:-3}"); do
    for size in 2048 4096; do
        "$here/../igpu-only/run.sh" node "$here/bench.mjs" "{\"name\":\"battle, WebGL 2, one $size map\",\"gpu\":\"webgl2\",\"site\":\"$dir/site-webgl2/play\",\"args\":\"--spectate|--reveal|--ai|hard|--enemy|apa|--teams|111222|--map|zh:Defcon6|--quality|high|--camera|far|--view|battle|--ticks|15000\",\"query\":\"&shadow=$size\",\"secs\":20,\"settle\":4}" >> "$log" || true
    done
done
node "$here/table.mjs" "$log"
