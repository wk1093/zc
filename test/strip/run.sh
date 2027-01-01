#!/bin/bash
# Release builds strip executables and shared libraries by default; debug builds,
# `-g` in cflags and `strip = false` keep the symbol table, and `strip` in a
# profile overrides both. A stripped shared library still exports its API.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-native}
cd "$(dirname "$0")"
rm -rf work && mkdir -p work/lib/src work/app/src && cd work
printf '[project]\nname = lib\ntarget = lib\noutput = lib\n' > lib/project.zproj
printf 'int lib_answer() { return 42; }\n' > lib/src/api.z
printf 'import lib::api;\nint c::main() { return api::lib_answer(); }\n' > app/src/main.z

# symbols <file>: "yes" when the file has a static symbol table (.symtab).
symbols() { readelf -S "$1" | grep -q '\.symtab' && echo yes || echo no; }

# check <label> <expected> <[build]/[profile] text> <zc build options...>
check() {
    local label=$1 want=$2 extra=$3; shift 3
    printf '[project]\nname = app\ntarget = exe\noutput = app\n\n[build]\nlib_dirs = %s\ndylib_dirs = none\n%b' \
        "$PWD/lib/build" "$extra" > app/project.zproj
    rm -rf app/build
    "$ZC" build app --backend="$BACKEND" "$@" > build.log 2>&1 || { echo "$label: build failed"; cat build.log; exit 1; }
    if [ "$BACKEND" = c ]; then make -s -C app/build/c > build.log 2>&1 || { cat build.log; exit 1; }; exe=app/build/c/app; else exe=app/build/app; fi
    got=$(symbols "$exe")
    test "$got" = "$want" || { echo "$label: symbol table $got, expected $want"; exit 1; }
    echo "$label: symbols $got"
}

"$ZC" build lib --backend="$BACKEND" > build.log 2>&1 || { cat build.log; exit 1; }
if [ "$BACKEND" != c ]; then
    test "$(symbols lib/build/liblib.so)" = no || { echo "shared library not stripped"; exit 1; }
    nm -D --defined-only lib/build/liblib.so | grep -q lib_answer || { echo "stripped library lost its API"; exit 1; }
fi
check release no ''
check debug yes '' --debug
check strip-false yes 'strip = false\n'
check cflags-g yes 'cflags = -g\n'
check profile-strip no 'cflags = -g\n[profile.release]\nstrip = true\n'
cd .. && rm -rf work
