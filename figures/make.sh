#!/bin/sh
# Rebuild every figure in this folder from the code as it stands. Run from anywhere.
#   figures/make.sh
set -eu
cd "$(dirname "$0")/.."
python3 viewer/extract_py.py repos/theo/src viewer/out/theo-before.json --title "Theo back end"
python3 viewer/build.py viewer/out/theo-before.json figures/theo-original-by-package.html
python3 viewer/same_scope.py viewer/out/theo-before.json viewer/out/theo-before-same-scope.json
python3 viewer/compare.py viewer/out/theo-before-same-scope.json figures/theo-compare.html
python3 viewer/all_modules.py viewer/out/theo-before.json systems/theo figures/theo-all-modules.html
python3 tool/pow.py view systems/theo
