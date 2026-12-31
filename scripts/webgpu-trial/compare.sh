#!/usr/bin/env bash
# Compares the browser build for WebGL 2 with the one for WebGPU, turn by turn, on the integrated Radeon
# only, and prints a table of medians. For the trial of WebGPU (ticket #97); an idle chip gives figures
# that can be trusted.
#
#   G2_WEB_PROFILE=release G2_WEB_SITE=$DIR/site-webgl2 scripts/build-web.sh --no-maps
#   G2_WEB_PROFILE=release G2_WEB_GPU=webgpu G2_WEB_SITE=$DIR/site-webgpu scripts/build-web.sh --no-maps
#   PLAYWRIGHT=.../node_modules CHROMIUM=.../chrome-headless-shell scripts/webgpu-trial/compare.sh $DIR [rounds] [seconds]
#
# The battle is on an original map: put scripts/copy-maps.sh's maps into both sites' play/maps.
# A run is $seconds (25) of play after some 25 of loading. SCENES="battle" leaves out the base.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dir=$1 rounds=${2:-3} secs=${3:-25}
: "${PLAYWRIGHT:?the node_modules that has playwright-core}" "${CHROMIUM:?a Chromium of 121 or later}"
log=$dir/compare-$(date +%m%d-%H%M).jsonl
base='--spectate|--reveal|--seed|1|--quality|high|--ticks|9000'
battle=${BATTLE:-'--spectate|--reveal|--ai|hard|--enemy|apa|--teams|111222|--map|zh:Defcon6|--quality|high|--camera|far|--view|battle|--ticks|15000'}
run() { # name, gpu, args, query
    "$here/../igpu-only/run.sh" node "$here/bench.mjs" \
        "{\"name\":\"$1\",\"gpu\":\"$2\",\"site\":\"$dir/site-$2/play\",\"args\":\"$3\",\"query\":\"$4\",\"secs\":$secs,\"out\":\"$dir\"}" |
        tee -a "$log" | cut -c1-200 || echo "that run failed" >&2
}
for _ in $(seq "$rounds"); do
    for scene in ${SCENES:-battle base}; do
        args=$battle; [ "$scene" = base ] && args=$base
        run "$scene, WebGL 2, 1 cascade" webgl2 "$args" ""
        run "$scene, WebGPU, 1 cascade" webgpu "$args" "&cascades=1"
        run "$scene, WebGPU, 4 cascades" webgpu "$args" "&cascades=4"
    done
done
node "$here/table.mjs" "$log"
