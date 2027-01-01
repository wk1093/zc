#!/bin/bash
# zc fmt: formats input.z, then checks the result is stable and --check agrees.
# usage: run.sh <zc>
ZC=$(realpath "$1")
cd "$(dirname "$0")"
"$ZC" fmt - < input.z > formatted.z
cat formatted.z
echo "== second pass"
"$ZC" fmt - < formatted.z | cmp - formatted.z && echo stable
cp input.z work.z
"$ZC" fmt --check work.z; echo "check before: $?"
"$ZC" fmt work.z && "$ZC" fmt --check work.z; echo "check after: $?"
