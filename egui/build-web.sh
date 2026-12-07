#!/bin/sh
# Size-optimized web (WASM) build of trguing-web.
#
# Pipeline: cargo release profile (opt-level "z", fat LTO, panic=abort,
# strip=debuginfo) -> wasm-bindgen glue -> wasm-opt -Oz.
set -eu
cd "$(dirname "$0")"

cargo build --release -p trguing-web --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir trguing-web/pkg \
    target/wasm32-unknown-unknown/release/trguing_web.wasm

# wasm-opt shrinks the glue output further. --strip-debug removes the name
# section only; the target_features section must survive so browsers enable
# the wasm features rustc compiled with.
OPT=$(command -v wasm-opt || echo "$HOME/.local/bin/wasm-opt")
if [ -x "$OPT" ]; then
    "$OPT" -Oz --strip-debug -o trguing-web/pkg/trguing_web_bg.wasm \
        trguing-web/pkg/trguing_web_bg.wasm
else
    echo "warning: wasm-opt not found; skipping final optimization" >&2
fi

ls -l trguing-web/pkg/trguing_web_bg.wasm
printf "gzip size: "
gzip -c trguing-web/pkg/trguing_web_bg.wasm | wc -c