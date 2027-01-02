#!/bin/bash
# Builds release archives of zc and the Z standard library for several targets.
#
# usage: scripts/release.sh [--version V] [--out DIR] [--zc PATH] [triple...]
#
# For every target triple this produces DIR/zc-V-TRIPLE.tar.gz containing
#   lib/z/libzlang.a, lib/z/libzlang.so the standard library (static-only on MinGW)
#   lib/z/sym/, lib/z/doc/             its interfaces and API documentation
#   bin/zc                             the compiler, when it can be linked for TRIPLE
#   share/doc/z/                       the language documentation
#
# The standard library only needs a C toolchain for the target, so it is built
# for every triple. The compiler itself links libclang and json-c, which must be
# available for the target: on the host they are, for other targets point
# SYSROOT_<triple> (dashes as underscores) at a sysroot that has them. Targets
# without them get a library-only archive, enough to cross-compile Z programs
# with a host zc (`zc build --triple=TRIPLE`, lib_dirs = <archive>/lib/z).
#
# The C compiler for a triple is CC_<triple> (dashes as underscores), else
# TRIPLE-gcc when installed, else clang. Default triples: the host,
# aarch64-linux-gnu, riscv64-linux-gnu and x86_64-w64-mingw32.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
VERSION=$(git -C "$ROOT" describe --tags --always 2>/dev/null || echo dev)
OUT=$ROOT/dist
ZC=$ROOT/build/zc
TRIPLES=()
while [ $# -gt 0 ]; do
    case "$1" in
        --version) VERSION=$2; shift 2;;
        --out) OUT=$(realpath -m "$2"); shift 2;;
        --zc) ZC=$(realpath "$2"); shift 2;;
        -h|--help) sed -n '2,20p' "$0"; exit 0;;
        -*) echo "unknown option $1" >&2; exit 2;;
        *) TRIPLES+=("$1"); shift;;
    esac
done
[ -x "$ZC" ] || { echo "error: no compiler at $ZC (build it with \`zc build .\` or pass --zc)" >&2; exit 1; }
HOST=$(${CC:-cc} -dumpmachine 2>/dev/null | sed 's/-pc-/-/; s/-unknown-/-/')
[ ${#TRIPLES[@]} -eq 0 ] && TRIPLES=("$HOST" aarch64-linux-gnu riscv64-linux-gnu x86_64-w64-mingw32)

WORK=$(mktemp -d /tmp/zc-release.XXXXXX)
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"

env_for() { # PREFIX triple -> value of $PREFIX_triple
    local name="$1_${2//[-.]/_}"
    echo "${!name:-}"
}

cc_for() {
    local cc; cc=$(env_for CC "$1")
    if [ -n "$cc" ]; then echo "$cc"
    elif [ "$1" = "$HOST" ]; then echo "${CC:-gcc}"
    elif command -v "$1-gcc" >/dev/null; then echo "$1-gcc"
    else echo clang
    fi
}

log() { echo "[$1] $2"; }
status=0
for t in "${TRIPLES[@]}"; do
    cc=$(cc_for "$t")
    stage=$WORK/$t
    pkg=$stage/zc-$VERSION-$t
    mkdir -p "$pkg/lib/z" "$pkg/share/doc/z"
    flags=(--cc="$cc")
    [ "$t" != "$HOST" ] && flags+=(--triple="$t")
    sysroot=$(env_for SYSROOT "$t")

    # The standard library.
    cp -r "$ROOT/zstd" "$stage/zstd"
    rm -rf "$stage/zstd/build"
    if [[ "$t" == *mingw* ]]; then
        sed -i 's/^target = lib$/target = stlib/' "$stage/zstd/project.zproj"
    fi
    if ! "$ZC" install "$stage/zstd" --prefix="$pkg" "${flags[@]}" > "$stage/zstd.log" 2>&1; then
        log "$t" "standard library failed to build with $cc, skipped:"
        grep -m5 "error" "$stage/zstd.log" | sed 's/^/    /'
        status=1
        continue
    fi
    rm -f "$pkg/lib/z/.installed/zlang.files"
    rmdir "$pkg/lib/z/.installed"
    log "$t" "standard library built with $cc"

    # The compiler.
    if [ "$t" = "$HOST" ] || [ -n "$sysroot" ]; then
        mkdir -p "$stage/zc"
        cp -r "$ROOT/src" "$stage/zc/"
        sed -e "s#^z *= *path:.*#z = path:$stage/zstd#" "$ROOT/project.zproj" > "$stage/zc/project.zproj"
        if [ -n "$sysroot" ]; then
            sed -i -e "s#^ldflags *=#ldflags = --sysroot=$sysroot#" "$stage/zc/project.zproj"
            echo "cflags = --sysroot=$sysroot" >> "$stage/zc/project.zproj"
        fi
        if (cd "$stage/zc" && "$ZC" build . "${flags[@]}") > "$stage/zc.log" 2>&1; then
            mkdir -p "$pkg/bin"
            exe=$stage/zc/build/zc; [ -f "$exe.exe" ] && exe=$exe.exe
            cp "$exe" "$pkg/bin/"
            log "$t" "compiler built"
        else
            log "$t" "compiler failed to build, the archive has the standard library only:"
            grep -m5 "error" "$stage/zc.log" | sed 's/^/    /'
        fi
    else
        log "$t" "no SYSROOT_${t//[-.]/_} with libclang and json-c: the archive has the standard library only"
    fi

    cp -r "$ROOT/docs/." "$pkg/share/doc/z/"
    cp "$ROOT/LICENSE" "$pkg/share/doc/z/LICENSE"
    tar -C "$stage" -czf "$OUT/zc-$VERSION-$t.tar.gz" "zc-$VERSION-$t"
    log "$t" "wrote $OUT/zc-$VERSION-$t.tar.gz"
done
exit $status
