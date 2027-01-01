#!/bin/bash
# Cross-checks zc's C ABI against the target's C compiler in both directions.
# usage: run.sh <zc> <triple> <cc> [runner]
#   run.sh ../../build/zc x86_64-linux-gnu gcc
#   run.sh ../../build/zc aarch64-linux-gnu aarch64-linux-gnu-gcc "qemu-aarch64 -L /usr/aarch64-linux-gnu"
#   run.sh ../../build/zc x86_64-w64-mingw32 x86_64-w64-mingw32-gcc wine
set -e
ZC=$(realpath "$1"); TRIPLE=$2; CC=$3; RUN=$4; BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
python3 - <<'PY'
import os
t = open('zmain.in').read()
t = t.replace('@IMPL@', open('csrc/impl.h').read()).replace('@CHECKS@', open('csrc/checks.h').read())
os.makedirs('src', exist_ok=True)
open('src/main.z', 'w').write(t)
PY
rm -rf build && mkdir -p build
CTARGET=; case "$(basename "$CC")" in *clang*) CTARGET=--target=$TRIPLE;; esac
$CC $CTARGET -O1 -c csrc/cside.c -o build/cside.o
"$ZC" build . --backend=$BACKEND --triple=$TRIPLE --cc=$CC --out-dir=build 2>&1 | grep -v "attribute__\|previous def" | grep -v "^  \|^C sources" | sed -e "s#$PWD/##" -e 's#^Build complete: build/c$#Build complete: build/cabi#'
if [ "$BACKEND" = c ]; then make -s -C build/c OUTDIR=.. CC="$CC $CTARGET" > build/make.log 2>&1 || { cat build/make.log; exit 1; }; fi
exe=build/cabi; [ -f build/cabi.exe ] && exe=build/cabi.exe
$RUN ./$exe
