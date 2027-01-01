#!/bin/bash
# zc dist and multi-target builds: an archive per triple holding the outputs and
# their non-system shared libraries; a triple without a toolchain is skipped
# without failing the others.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
ZSTD=$(realpath ../../zstd/build)
unset ZC_DYLIB_DIR ZC_PREFIX ZC_LIB_DIR
rm -rf work && mkdir work && cd work

project() { # name target
    mkdir -p "$1/src"
    printf '[project]\nname = %s\nversion = 0.3.0\ntarget = %s\noutput = %s\n\n[build]\nsrc = src\nout = build\nlib_dirs = %s\ndylib_dirs = %s\n' \
        "$1" "$2" "$1" "$ZSTD" "$PWD/greet/build" > "$1/project.zproj"
}
project greet dylib
printf 'import z::io;\nvoid hello(const char *who) { io::printf("hello, %%s\\n", who); }\n' > greet/src/hello.z
project app exe
printf 'import greet::hello;\nint c::main() {\n    hello::hello("dist");\n    return 0;\n}\n' > app/src/main.z


"$ZC" build greet --backend=$BACKEND 2>&1 | grep '^error'
echo "== dist host"
"$ZC" dist app --backend=$BACKEND 2>&1 | grep -E '^(error|  bundle|Packaged)' | sed "s|$PWD/||; s|  bundle *[^ ]*/|  bundle |; s|-[a-z0-9_]*-[a-z0-9_-]*\.tar|-HOST.tar|"
archive=$(ls app/build/dist/app-0.3.0-*.tar.gz)
tar tzf "$archive" | sed 's|^[^/]*/||' | grep -v -e '/$' -e '^$' | sort
mkdir x && tar xzf "$archive" -C x && x/*/bin/app

echo "== multi-target"
# A triple without a cross toolchain is reported and skipped.
"$ZC" build app --backend=$BACKEND --target="$(uname -m)-linux-gnu,aarch64-apple-darwin" 2>&1 \
    | grep -E '^  [a-z0-9_]+-[a-z0-9_-]+ +(ok|skipped|failed)|targets succeeded' | sed "s|$(uname -m)-linux-gnu|HOST|; s/ \+/ /g"
test -x app/build/"$(uname -m)"-linux-gnu/app && echo "host output ok"

echo "== c backend"
# The C package needs no compiler: the archive holds the generated sources.
project solo exe
printf 'import z::io;\nint c::main() {\n    io::printf("solo\\n");\n    return 0;\n}\n' > solo/src/main.z
"$ZC" dist solo --backend=c 2>&1 | grep -E '^(error|Packaged)' | sed "s|$PWD/||; s|-[a-z0-9_]*-[a-z0-9_-]*\.tar|-HOST.tar|"
tar tzf solo/build/dist/solo-0.3.0-*.tar.gz | sed 's|^[^/]*/||' | grep -E '^(Makefile|src/main\.c|deps/zlang/io\.c)$' | LC_ALL=C sort
