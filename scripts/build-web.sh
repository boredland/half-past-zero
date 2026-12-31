#!/usr/bin/env bash
# Builds the website into dist/web: the landing page (site/) and under play/ the game: its page,
# the game as WebAssembly and the maps it downloads as they are played. `npx cf deploy` puts it
# online with the multiplayer server (cloudflare.config.ts), `npx cf dev` runs both here.
# Needs the wasm32-unknown-unknown target (rustup target add wasm32-unknown-unknown) and
# wasm-bindgen of the version Cargo.lock names (cargo install wasm-bindgen-cli --version ...).
# With wasm-opt (binaryen) on the PATH the download gets smaller.
#
# G2_WEB_PROFILE=release builds with that cargo profile instead: a bigger game, much sooner.
#
# G2_WEB_GPU=webgpu draws with WebGPU in place of WebGL 2. G2_WEB_SITE is where it all goes.
#
# Usage: scripts/build-web.sh [--no-maps]
set -euo pipefail
cd "$(dirname "$0")/.."

SITE=${G2_WEB_SITE:-dist/web}
GPU=${G2_WEB_GPU:-webgl2}
OUT=$SITE/play
PROFILE=${G2_WEB_PROFILE:-web}
want=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, ""); print }' Cargo.lock)
have=$(wasm-bindgen --version 2>/dev/null | awk '{ print $2 }' || true)
[ "$have" = "$want" ] || { echo "needs wasm-bindgen $want (found: ${have:-none}): cargo install wasm-bindgen-cli --version $want" >&2; exit 1; }

cargo build --profile "$PROFILE" --target wasm32-unknown-unknown -p g2-client --features "$GPU"
# Emptied, not replaced: `cf dev` watches the folder.
mkdir -p "$SITE" && find "$SITE" -mindepth 1 -delete
mkdir -p "$OUT"
cp -r site/. "$SITE"
wasm-bindgen --target web --no-typescript --out-dir "$OUT" --out-name g2-client "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/$PROFILE/g2-client.wasm"
cp crates/g2-client/voice/lines.pack crates/g2-client/sound/effects.pack "$OUT"
# The briefing films, each downloaded when it is played (web/index.html).
mkdir -p "$OUT/films"
cp crates/g2-client/film/*.webm crates/g2-client/film/*.vtt "$OUT/films"
if [ "$PROFILE" = web ] && command -v wasm-opt >/dev/null; then
    # Only what rustc's own output uses, which every browser with WebGL 2 of the last years runs:
    # --all-features would let it write what browsers can't read yet.
    wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
        --enable-reference-types --enable-multivalue -o "$OUT/opt.wasm" "$OUT/g2-client_bg.wasm"
    mv "$OUT/opt.wasm" "$OUT/g2-client_bg.wasm"
else
    echo "without wasm-opt's size pass" >&2
fi
size=$(wc -c < "$OUT/g2-client_bg.wasm")
# Compressed here and unpacked by the page: the server takes no file over 25 MB.
gzip -9 "$OUT/g2-client_bg.wasm"
packed=$(wc -c < "$OUT/g2-client_bg.wasm.gz")
[ "$packed" -lt $((25 * 1024 * 1024)) ] || { echo "the game is $packed bytes packed, over the 25 MB a file may have" >&2; exit 1; }
sed "s/<html lang=\"en\" data-gpu=\"webgl2\">/<html lang=\"en\" data-gpu=\"$GPU\" data-size=\"$packed\">/" web/index.html > "$OUT/index.html"

mkdir -p "$OUT/maps"
if [ "${1:-}" != --no-maps ]; then
    scripts/copy-maps.sh "$OUT/maps"
    cargo run --release -p g2-tools -- map-index > "$OUT/maps/index.txt"
fi
echo "$SITE: $(du -sh "$SITE" | cut -f1), the game $((size / 1024 / 1024)) MB, $((packed / 1024 / 1024)) MB to download"
