#!/bin/bash
# Incremental builds: after each edit, prints which modules were rebuilt and the program's output.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
rm -rf build src && mkdir src
printf 'int a_val() { return 1; }\n' > src/a.z
printf 'import inc::a;\nint b_val() { return a::a_val() + 10; }\n' > src/b.z
printf 'import inc::b;\nimport z::io;\nint c::main() { io::printf("%%d\\n", b::b_val()); return 0; }\n' > src/main.z
step() {
    echo "== $1"
    "$ZC" build . --backend=$BACKEND 2>&1 | sed -n 's/^  \[ *[0-9]*\/[0-9]*\] \([^ ]*\)/rebuilt \1/p; s/^  \(front\|transpile\) *\([^ ]*\) .*/rebuilt \2/p; s/^  bindgen *\([^ ]*\) .*/bindgen \1/p; s/^  link .*/linked/p; /^error/p'
    [ -x build/inc ] && ./build/inc
    sleep 1   # mtime granularity on some file systems
}
step "first build"
step "no change"
sed -i 's/return 1/return 2/' src/a.z; step "body of a changed"
echo 'int a_new() { return 5; }' >> src/a.z; step "unused export added to a"
sed -i 's/^int a_val/long a_val/' src/a.z; step "export of a used by b changed"
echo 'int broken( {' >> src/a.z; step "a broken"
sed -i '$d' src/a.z; step "a fixed"
printf 'import inc::b;\nint a_val() { return 1; }\n' > src/a.z; rm -f build/inc; step "import cycle"

set -e
rm src/a.z src/b.z
mkdir -p include lib/src
printf '\ninclude_dirs = include\n' >> project.zproj
printf '#include "value.h"\nstatic inline int value(void) { return VALUE; }\n' > include/outer.h
printf '#define VALUE 3\n' > include/value.h
printf 'cdep "outer.h";\nimport z::io;\nint c::main() { io::printf("%%d\\n", c::value()); return 0; }\n' > src/main.z
step "uses C header"
printf '#define VALUE 7\n' > include/value.h
step "transitive C header changed"
step "header unchanged"
printf 'typedef struct ApiPoint { int x; } ApiPoint;\n' > include/api.h
printf '[bindgen]\nmodule = inc::api\nheaders = api.h\ninclude_dirs = include\n' > src/api.zgen
step "bindgen module added"
step "bindgen inputs unchanged"
printf 'typedef struct ApiPoint { int x; int y; } ApiPoint;\n' > include/api.h
step "bindgen header changed"
touch include/api.h
step "bindgen header touched"
touch src/api.zgen
step "bindgen config touched"
step "bindgen inputs unchanged again"
rm src/api.zgen

printf '[project]\nname = dep\ntarget = stlib\n' > lib/project.zproj
printf '#Xdefine VALUE() 5\n' > lib/src/value.z
sed -i 's|^lib_dirs.*|&, lib/build|' project.zproj
printf 'import dep::value;\nimport z::io;\nint c::main() { io::printf("%%d\\n", value::VALUE()); return 0; }\n' > src/main.z
"$ZC" build lib --backend="$BACKEND" > lib/build.log 2>&1 || { cat lib/build.log; exit 1; }
stamp=$(date +%s)
touch -m -d "@$stamp.1" lib/build/libdep.a lib/build/sym/dep.value.sym
step "uses external macro"
printf '#Xdefine VALUE() 9\n' > lib/src/value.z
"$ZC" build lib --backend="$BACKEND" > lib/build.log 2>&1 || { cat lib/build.log; exit 1; }
touch -m -d "@$stamp.2" lib/build/libdep.a lib/build/sym/dep.value.sym
step "external macro changed within timestamp second"
