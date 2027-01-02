#!/bin/bash
# zc install / uninstall: static and shared libraries go to PREFIX/lib/z (+ sym/),
# executables to PREFIX/bin; consumers find them through dylib_dirs and link
# only what they import (plus the static libraries those depend on).
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
ZSTD=$(realpath ../../zstd/build)
unset ZC_DYLIB_DIR ZC_PREFIX
rm -rf work && mkdir work && cd work
PREFIX=$PWD/prefix

project() { # name target output
    mkdir -p "$1/src"
    printf '[project]\nname = %s\ntarget = %s\noutput = %s\n\n[build]\nsrc = src\nout = build\nlib_dirs = %s\ndylib_dirs = %s\n' \
        "$1" "$2" "$3" "$ZSTD" "$PREFIX/lib/z" > "$1/project.zproj"
}
build() { "$ZC" build "$1" --backend=$BACKEND 2>&1 | grep -E '^(error|Build complete)' | sed "s|$PWD/||"; }
install() { "$ZC" install "$@" -j 2 --backend="$BACKEND" --prefix="$PREFIX" 2>&1 | sed "s|$PWD/||" | grep '^Installed '; }

project shapes stlib shapes
printf '/// The area of a rectangle.\nint area(int w, int h) { return w * h; }\n' > shapes/src/geo.z
project extra lib extra
printf 'import shapes::geo;\nint double_area(int w, int h) { return geo::area(w, h) * 2; }\n' > extra/src/util.z
project greet dylib greet
printf 'import z::io;\nvoid hello(const char *who) { io::printf("hello, %%s\\n", who); }\n' > greet/src/hello.z
project app exe app
printf 'import z::io;\nimport extra::util;\nimport greet::hello;\nint c::main(int argc, char **argv) {\n    hello::hello("installed");\n    io::printf("%%d\\n", util::double_area(3, 4));\n    for (int i = 1; i < argc; i++) io::printf("[%%s]\\n", argv[i]);\n    return 0;\n}\n' > app/src/main.z

echo "== libraries"
install shapes
build extra
test -f extra/build/libextra.so && test -f extra/build/libextra.a || exit 1
# Installing what was just built compiles, links and writes nothing in the build.
touch built.stamp
install extra
changed=$(find extra/build -newer built.stamp)
test -z "$changed" || { echo "install rebuilt: $changed"; exit 1; }
install greet
# A build followed by an install with a different zc (e.g. `zc build` then
# `sudo zc install` picking up another copy) builds nothing, even when the
# library is already installed where its own modules could be resolved from.
mkdir -p other/bin && cp "$ZC" other/bin/zc && printf '\0' >> other/bin/zc
project pair lib pair
printf 'int base() { return 1; }\n' > pair/src/a.z
printf 'import pair::a;\nint twice() { return a::base() * 2; }\n' > pair/src/b.z
quiet_install() { "$1" install pair -j 2 --backend="$BACKEND" --prefix="$PREFIX" > pair.log 2>&1 || { cat pair.log; exit 1; }; }
quiet_install "$ZC"
for zcs in "$ZC other/bin/zc" "other/bin/zc $ZC"; do
    set -- $zcs
    "$1" build pair --backend="$BACKEND" > pair.log 2>&1 || { cat pair.log; exit 1; }
    touch pair.stamp
    quiet_install "$2"
    changed=$(find pair/build "$PREFIX" -newer pair.stamp)
    test -z "$changed" || { echo "install with another zc rebuilt: $changed"; cat pair.log; exit 1; }
done
"$ZC" uninstall pair --prefix="$PREFIX" > pair.log 2>&1
echo "== app"
build app
./app/build/app
install app
"$PREFIX/bin/app"
# Installing an unchanged project again writes nothing, so builds that search
# the prefix stay up to date.
touch reinstall.stamp
"$ZC" install greet -j 2 --backend="$BACKEND" --prefix="$PREFIX" > reinstall.log 2>&1 || { cat reinstall.log; exit 1; }
changed=$(find "$PREFIX" -newer reinstall.stamp)
test -z "$changed" || { echo "unchanged reinstall wrote: $changed"; exit 1; }
# Reinstalling a changed library replaces the file instead of rewriting it in
# place, which would crash programs (such as an installed zc) that have the old
# one mapped.
inode=$(stat -c %i "$PREFIX/lib/z/libgreet.so")
printf 'int greet_version() { return 2; }\n' >> greet/src/hello.z
"$ZC" install greet -j 2 --backend="$BACKEND" --prefix="$PREFIX" > reinstall.log 2>&1 || { cat reinstall.log; exit 1; }
test "$(stat -c %i "$PREFIX/lib/z/libgreet.so")" != "$inode" || { echo "libgreet.so rewritten in place"; exit 1; }
ls "$PREFIX/lib/z" | grep -F .zc-new && exit 1
"$PREFIX/bin/app" | head -1
echo "== run with arguments"
"$ZC" run app --backend="$BACKEND" -- 'two words' --backend=literal '' | sed -n '/^\[/p'
"$ZC" run app stray
echo "exit: $?"
echo "== linkage"
(
    set -e
    needed() { readelf -d app/build/app | grep -Fq "Shared library: [$1]"; }
    needed libextra.so
    needed libgreet.so
    "$ZC" build app --backend="$BACKEND" --static > static.log 2>&1 || { cat static.log; exit 1; }
    if needed libextra.so; then exit 1; fi
    needed libgreet.so
    test "$(./app/build/app | tail -1)" = 24
    echo "default shared; --static picks archive and keeps shared-only dependency"
    printf '\n[linkage]\nextra = dylib\n' >> app/project.zproj
    "$ZC" build app --backend="$BACKEND" --static > static.log 2>&1 || { cat static.log; exit 1; }
    needed libextra.so
    grep -F "warning: --static honors explicit dynamic linkage for 'extra'" static.log
    sed -i 's/^extra = dylib$/extra = static/' app/project.zproj
    "$ZC" build app --backend="$BACKEND" > static.log 2>&1 || { cat static.log; exit 1; }
    if needed libextra.so; then exit 1; fi
    echo "explicit static linkage overrides the default"
    "$ZC" build app --backend="$BACKEND" --force-dynamic > static.log 2>&1 || { cat static.log; exit 1; }
    needed libextra.so
    echo "--force-dynamic overrides explicit static linkage"
    if "$ZC" build app --backend="$BACKEND" --force-static > static.log 2>&1; then exit 1; fi
    grep -F "error: --force-static: library 'greet' has no static variant" static.log | sed "s| in .*||"
    if "$ZC" build app --backend="$BACKEND" --static --dynamic > static.log 2>&1; then exit 1; fi
    cat static.log
    # A linkage flag builds only that variant of a generic library.
    project solo lib solo
    printf 'int one() { return 1; }\n' > solo/src/one.z
    "$ZC" build solo --backend="$BACKEND" --static > solo.log 2>&1 || { cat solo.log; exit 1; }
    ls solo/build | grep -E '^libsolo\.'
    rm -rf solo/build
    "$ZC" build solo --backend="$BACKEND" --dynamic > solo.log 2>&1 || { cat solo.log; exit 1; }
    ls solo/build | grep -E '^libsolo\.'
    "$ZC" build greet --backend="$BACKEND" --static 2>&1 | grep -E '^(warning|error)'
    "$ZC" build greet --backend="$BACKEND" --force-static 2>&1 | grep -E '^(warning|error)'
    # C libraries: cfoo has both variants, cbar only an archive.
    mkdir -p clib
    printf 'int cfoo(void) { return 40; }\n' > clib/foo.c
    printf 'int cbar(void) { return 2; }\n' > clib/bar.c
    gcc -c -fPIC clib/foo.c -o clib/foo.o && gcc -c -fPIC clib/bar.c -o clib/bar.o
    ar rcs clib/libcfoo.a clib/foo.o && gcc -shared clib/foo.o -o clib/libcfoo.so && ar rcs clib/libcbar.a clib/bar.o
    project cuse exe cuse
    printf 'ldflags = -L%s -Wl,-rpath,%s\nlibs = -lcfoo, -lcbar\n' "$PWD/clib" "$PWD/clib" >> cuse/project.zproj
    printf 'import z::io;\ncextern { int cfoo(); int cbar(); }\nint c::main() { io::printf("%%d\\n", c::cfoo() + c::cbar()); return 0; }\n' > cuse/src/main.z
    for mode in --static --dynamic --force-dynamic; do
        echo "C libraries $mode:"
        "$ZC" build cuse --backend="$BACKEND" $mode 2>&1 | grep -E '^(warning|error)' | grep -v 'could not select'
        test -x cuse/build/cuse && ./cuse/build/cuse && grep -o 'libcfoo\.a' cuse/build/obj/.zc-link
        rm -rf cuse/build
    done
    printf 'int new_api() { return 1; }\n' >> extra/src/util.z
    "$ZC" build extra --backend="$BACKEND" > rebuild.log 2>&1 || { cat rebuild.log; exit 1; }
    nm extra/build/libextra.a | grep -q 'new_api'
    nm -D extra/build/libextra.so | grep -q 'new_api'
) || exit 1
echo "== layout"
(cd "$PREFIX" && find . -type f | LC_ALL=C sort)
head -1 "$PREFIX/lib/z/sym/shapes.geo.sym"
head -1 "$PREFIX/lib/z/sym/greet.hello.sym"
echo "== uninstall"
"$ZC" uninstall greet --prefix="$PREFIX" 2>&1 | sed "s|$PWD/||"
"$ZC" uninstall app --prefix="$PREFIX" 2>&1 | sed "s|$PWD/||"
"$ZC" uninstall extra --prefix="$PREFIX" 2>&1 | sed "s|$PWD/||"
"$ZC" uninstall nothing --prefix="$PREFIX" 2>&1 | sed "s|$PWD/||"
(cd "$PREFIX" && find . -type f | LC_ALL=C sort)

echo "== install deps"
# [install] deps = true also installs the [deps] libraries (transitively, in
# build order); without it only the project is installed.
DPREFIX=$PWD/dprefix
project dcore stlib dcore
printf 'int base() { return 20; }\n' > dcore/src/core.z
project dmid lib dmid
printf '\n[deps]\ndcore = path:../dcore\n' >> dmid/project.zproj
printf 'import dcore::core;\nint answer() { return core::base() * 2 + 2; }\n' > dmid/src/mid.z
project dapp exe dapp
printf '\n[deps]\ndmid = path:../dmid\n' >> dapp/project.zproj
printf 'import z::io;\nimport dmid::mid;\nint c::main() { io::printf("%%d\\n", mid::answer()); return 0; }\n' > dapp/src/main.z
dinstall() { "$ZC" install dapp -j 2 --backend="$BACKEND" --prefix="$DPREFIX" 2>&1 | sed "s|$PWD/||" | grep -E '^(Installed|error)' | grep -v -E 'source files|zsrc'; }
dinstall
printf '\n[install]\ndeps = true\n' >> dapp/project.zproj
dinstall
"$DPREFIX/bin/dapp"
printf 'bogus = 1\n' >> dapp/project.zproj
"$ZC" install dapp --prefix="$DPREFIX" 2>&1 | tail -1
echo "== target-specific standard library"
(
    set -e
    unset ZC_LIB_DIR CC
    triple=$(gcc -dumpmachine)
    sdk=$PWD/sdk
    mkdir -p "$sdk/bin" "$sdk/lib/z/$triple" target-app/src
    cp "$ZC" "$sdk/bin/zc"
    printf '[project]\nname = targetapp\n\n[build]\ndylib_dirs = empty\n' > target-app/project.zproj
    printf 'import z::io;\nint c::main() { io::println("target stdlib"); return 0; }\n' > target-app/src/main.z
    if "$sdk/bin/zc" build target-app --triple="$triple" --cc=gcc --backend="$BACKEND" > missing.log 2>&1; then
        echo "build unexpectedly succeeded without target standard library"
        exit 1
    fi
    grep -Fq "warning: Z standard library (libzlang.a) not found for target '$triple'" missing.log || { cat missing.log; exit 1; }
    echo "missing target stdlib diagnosed"
    for lib in "$ZSTD/libzlang.a" "$ZSTD/libzlang.so"; do
        if [ -f "$lib" ]; then cp "$lib" "$sdk/lib/z/$triple/"; fi
    done
    cp -r "$ZSTD/sym" "$sdk/lib/z/$triple/"
    "$sdk/bin/zc" run target-app --triple="$triple" --cc=gcc --backend="$BACKEND" > target.log 2>&1 || { cat target.log; exit 1; }
    tail -1 target.log
)
echo "== source checkout standard library"
(
    set -e
    unset ZC_LIB_DIR
    mkdir -p checkout/build checkout/zstd checkout-app/src
    cp "$ZC" checkout/build/zc
    cp -r "$ZSTD" checkout/zstd/build
    printf '[project]\nname = checkoutapp\n\n[build]\ndylib_dirs = empty\n' > checkout-app/project.zproj
    printf 'import z::io;\nint c::main() { io::println("checkout stdlib"); return 0; }\n' > checkout-app/src/main.z
    checkout/build/zc run checkout-app --backend="$BACKEND" > checkout.log 2>&1 || { cat checkout.log; exit 1; }
    tail -1 checkout.log
)
cd .. && rm -rf work
