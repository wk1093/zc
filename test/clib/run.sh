#!/bin/bash
# [clib.NAME] C libraries and [hooks]: a git-pinned make library, a path
# library built with `build = commands` and, when cmake is installed, a cmake
# library are built, bundled into a Z library, linked into an application
# dynamically and fully statically, and installed with their headers.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
ZSTD=$(realpath ../../zstd/build)
unset ZC_DYLIB_DIR ZC_PREFIX
rm -rf work && mkdir -p work && cd work
export ZC_CACHE=$PWD/cache GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
fail() { echo "$1"; cat log 2>/dev/null; exit 1; }

# A git repository with a Makefile-built static library.
mkdir -p cgit && (cd cgit &&
    printf 'int gadd(int a, int b) { return a + b + 1000; }\n' > g.c &&
    printf '/** Adds with an offset. */\nint gadd(int a, int b);\n' > g.h &&
    printf 'all: libg.a\nlibg.a: g.o\n\t$(AR) rcs $@ $^\ninstall: libg.a\n\tmkdir -p $(PREFIX)/lib $(PREFIX)/include\n\tcp libg.a $(PREFIX)/lib/\n\tcp g.h $(PREFIX)/include/\n' > Makefile &&
    git init -q && git add . && git -c user.name=t -c user.email=t@t commit -qm one) || fail "git setup failed"

# A local directory built with explicit commands.
mkdir -p cpath && printf 'int pmul(int a, int b) { return a * b; }\n' > cpath/p.c && printf 'int pmul(int a, int b);\n' > cpath/p.h

mkdir -p bind/src
cat > bind/project.zproj <<CONF
[project]
name = bind
target = lib

[build]
backend = $BACKEND

[hooks]
pre_build = printf 'pre %s\n' "\$ZC_PROJECT" >> "\$ZC_OUT/hooks.log"
post_build = printf 'post %s\n' "\$ZC_TARGET" >> "\$ZC_OUT/hooks.log"

[clib.g]
git = $PWD/cgit
build = make

[clib.p]
path = ../cpath
build = commands
command = \$CC \$CFLAGS -c p.c -o "\$ZC_BUILD/p.o"
command = mkdir -p "\$ZC_PREFIX/lib" "\$ZC_PREFIX/include" && ar rcs "\$ZC_PREFIX/lib/libp.a" "\$ZC_BUILD/p.o" && cp p.h "\$ZC_PREFIX/include/"
CONF
printf '[bindgen]\nmodule = bind::g\nheaders = g.h\n' > bind/src/g.zgen
printf '[bindgen]\nmodule = bind::p\nheaders = p.h\n' > bind/src/p.zgen
printf 'ns ::;\nimport bind::g;\nimport bind::p;\nint both(int a, int b) { return g::gadd(p::pmul(a, b), 1); }\n' > bind/src/root.z

mkdir -p app/src
printf '[project]\nname = app\ntarget = exe\n\n[build]\nbackend = %s\nlib_dirs = %s, %s\ndylib_dirs = %s\n' \
    "$BACKEND" "$ZSTD" "$PWD/bind/build" "$PWD/bind/build" > app/project.zproj
printf 'import z::io;\nimport bind;\nimport bind::g;\nint c::main() { io::printf("%%d %%d\\n", bind::both(6, 7), g::gadd(1, 2)); return 0; }\n' > app/src/main.z

"$ZC" build bind > log 2>&1 || fail "bind: build failed"
grep -q 'name = "g"' bind/zc.lock && grep -q "source = \"git+$PWD/cgit#" bind/zc.lock || fail "bind: git source not pinned"
! grep -q 'name = "p"' bind/zc.lock || fail "bind: path source pinned"
cat bind/build/hooks.log
"$ZC" build bind > log 2>&1 || fail "bind: rebuild failed"
! grep -qE 'clib|llvm|front|c  ' log || fail "bind: rebuild was not a no-op"

"$ZC" build app > log 2>&1 && ./app/build/app || fail "app: dynamic build failed"
# Checking one document (as the language server does) finds the library's C headers.
"$ZC" translate app/src/main.z > log 2>&1 || fail "app: translate could not find the library's C headers"
"$ZC" build app --static > log 2>&1 && ./app/build/app || fail "app: static build failed"
file -L app/build/app | grep -q 'statically linked' && echo "static: fully static" || fail "app: not fully static"

# The pin holds even when the repository moves on.
(cd cgit && sed -i 's/1000/2000/' g.c && git -c user.name=t -c user.email=t@t commit -qam two)
rm -rf bind/build && "$ZC" build bind > log 2>&1 && "$ZC" build app > log 2>&1 && ./app/build/app || fail "pinned rebuild failed"
"$ZC" update --project=bind > log 2>&1 && "$ZC" build bind > log 2>&1 && "$ZC" build app > log 2>&1 && ./app/build/app ||
    fail "update failed"

# Installing ships the C headers with the bindings; the installed copy works
# without the build tree.
"$ZC" install bind --prefix="$PWD/pfx" > log 2>&1 || fail "install failed"
sed -n 's|.*pfx/lib/z/||p' log | grep -E '^include/' | sort
grep -h '^CINCLUDE' pfx/lib/z/sym/bind.g.sym
mv bind/build bind/away
printf '[project]\nname = app\ntarget = exe\n\n[build]\nbackend = %s\nlib_dirs = %s\ndylib_dirs = %s\n' \
    "$BACKEND" "$ZSTD" "$PWD/pfx/lib/z" > app/project.zproj
rm -rf app/build && "$ZC" build app > log 2>&1 && ./app/build/app || fail "app: installed build failed"
mv bind/away bind/build

# system = only fails cleanly without pkg-config metadata.
mkdir -p sys/src && printf '[project]\nname = sys\ntarget = exe\n\n[clib.nope]\nsystem = only\npkgconfig = zc-test-missing-pkg\n' > sys/project.zproj
printf 'int c::main() { return 0; }\n' > sys/src/main.z
"$ZC" build sys > log 2>&1 && fail "sys: missing system library accepted"
grep -o 'error: \[clib.nope\][^;]*' log | head -1

if command -v cmake > /dev/null; then
    mkdir -p cm/src && (cd cm/src && printf 'int cm_val(void) { return 5; }\n' > cm.c && printf 'int cm_val(void);\n' > cm.h &&
        printf 'cmake_minimum_required(VERSION 3.10)\nproject(cm C)\nadd_library(cm cm.c)\ninstall(TARGETS cm)\ninstall(FILES cm.h DESTINATION include)\n' > CMakeLists.txt &&
        git init -q && git add . && git -c user.name=t -c user.email=t@t commit -qm one) || fail "cmake setup failed"
    mkdir -p cmapp/src && printf '[project]\nname = cmapp\ntarget = exe\n\n[build]\nbackend = %s\n' "$BACKEND" > cmapp/project.zproj
    printf 'import cmapp::cm;\nint c::main() { return cm::cm_val(); }\n' > cmapp/src/main.z
    (cd cmapp && "$ZC" add-c cm --git="$PWD/../cm/src" > ../log 2>&1) || fail "add-c failed"
    grep -q 'headers = cm.h' cmapp/src/cm.zgen || fail "add-c: wrong bindings"
    "$ZC" build cmapp > log 2>&1; ./cmapp/build/cmapp; [ $? = 5 ] || fail "cmake: wrong result"
fi
echo ok
cd .. && rm -rf work
