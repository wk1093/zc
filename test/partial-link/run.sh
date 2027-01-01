#!/bin/bash
# Partial static linking: an executable that calls one function of a static
# library keeps that function and drops the library's other functions, data and
# modules, on ELF (native) and, when their toolchains are installed, on COFF
# (MinGW) and Mach-O (clang + ld64.lld, linked without an SDK).
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
rm -rf work && mkdir -p work/parts/src work/app/src && cd work
printf '[project]\nname = parts\ntarget = stlib\noutput = parts\n' > parts/project.zproj
printf 'int used_fn() { return 42; }\nint unused_fn() { return 7; }\nchar unused_buffer[65536];\n' > parts/src/a.z
printf 'int other_unused() { return 9; }\n' > parts/src/b.z
# strip = false: the check reads the executable's symbol table.
printf '[project]\nname = app\ntarget = exe\noutput = app\n\n[build]\nlib_dirs = %s\ndylib_dirs = none\nstrip = false\n' \
    "$PWD/parts/build" > app/project.zproj
printf 'import parts::a;\nimport parts::b;\nint c::main() { return a::used_fn(); }\n' > app/src/main.z

# check <label> <zc build options...>: builds both projects and lists the
# library definitions left in the executable.
check() {
    local label=$1; shift
    rm -rf parts/build app/build
    "$ZC" build parts --backend="$BACKEND" --out-dir=parts/build "$@" > build.log 2>&1 &&
        "$ZC" build app --backend="$BACKEND" --out-dir=app/build "$@" >> build.log 2>&1 || { echo "$label: build failed"; cat build.log; exit 1; }
    local exe=app/build/app; [ -f "$exe.exe" ] && exe=$exe.exe
    kept=$(llvm-nm "$exe" 2>/dev/null | awk '$2 != "?" && $2 != "U"' |
           grep -oE 'F7used_fn|F9unused_fn|unused_buffer|other_unused' | sort -u | tr '\n' ' ')
    test "$kept" = "F7used_fn " || { echo "$label: kept ${kept:-nothing}"; exit 1; }
}

check native
./app/build/app; echo "native: exit $?, only used_fn linked"
check native-static --static
./app/build/app; echo "native --static: exit $?, only used_fn linked"

cross_cc() { # name target compile-args extra-link-args...: a clang driver for a cross target
    local name=$1 target=$2 cflags=$3; shift 3
    printf '#!/bin/sh\nfor a in "$@"; do case "$a" in -c|-E|-S) exec clang --target=%s %s "$@";; esac; done\n' "$target" "$cflags" > "$name"
    printf 'args=; for a in "$@"; do [ "$a" = -lm ] || args="$args '"'"'$a'"'"'"; done\n' >> "$name"
    printf 'eval exec clang --target=%s %s $args\n' "$target" "$*" >> "$name"
    chmod +x "$name"
}
if command -v clang > /dev/null && command -v ld.lld > /dev/null; then
    if command -v x86_64-w64-mingw32-gcc > /dev/null; then
        # GCC's -ffunction-sections output is not comdat-based, so the C backend is
        # checked with clang; LLVM-backend objects link through lld automatically.
        cc=x86_64-w64-mingw32-gcc
        if [ "$BACKEND" = c ]; then cross_cc mingw-clang x86_64-w64-mingw32 "" -fuse-ld=lld; cc=$PWD/mingw-clang; fi
        check mingw --triple=x86_64-w64-mingw32 --cc="$cc"
        check mingw-static --triple=x86_64-w64-mingw32 --cc="$cc" --force-static
    fi
    if command -v ld64.lld > /dev/null; then
        # A header-less SDK: clang supplies the freestanding headers and this stub
        # covers the rest of zc's C prelude, so host glibc headers stay out.
        mkdir -p sdk/usr/include/sys
        printf 'typedef long ssize_t;\ntypedef long long off_t;\ntypedef int pid_t;\n' > sdk/usr/include/sys/types.h
        for target in arm64-apple-macos11 x86_64-apple-macos11; do
            cross_cc "cc-$target" $target "-isysroot $PWD/sdk" -isysroot "$PWD/sdk" -fuse-ld=lld -nostdlib \
                -Wl,-undefined,dynamic_lookup -Wl,-e,_main
            check "$target" --triple=$target --cc="$PWD/cc-$target"
        done
    fi
fi
cd .. && rm -rf work
