#!/usr/bin/env bash
set -eu
ZC=$(realpath "$1")
cd "$(dirname "$0")"
mkdir -p include src

cat > include/api.h <<'EOF'
#ifndef API_H
#define API_H
#define __BASE 4
#define LIMIT (__BASE * 2)
#define STRINGIFY(x) #x
#define ADD(first, ...) ((first) + (__VA_ARGS__))
typedef struct Point { int x; } Point;
#define LITERAL(T) (T)
#define POINT LITERAL(Point){7}
#define DISABLED 1
#undef DISABLED
#define DENIED 2
#define NOT_LISTED 3
#endif
EOF
cat > src/api.zgen <<'EOF'
[bindgen]
module = demo::api
headers = api.h
include_dirs = include
defines = COMMAND_LINE_ONLY=1
allow = API_H, LIMIT, STRINGIFY, ADD, POINT, DISABLED, DENIED, COMMAND_LINE_ONLY
deny = DENIED
EOF

"$ZC" bindgen src/api.zgen --stdout > disabled.z
if grep '^#Xdefine ' disabled.z; then
    echo "macros should not be imported by default"
    exit 1
fi
echo "macros disabled by default"
printf 'import_macros = true\n' >> src/api.zgen
"$ZC" bindgen src/api.zgen --stdout > enabled.z
sed -n 's/^#Xdefine \([A-Za-z0-9_]*\).*/\1/p' enabled.z | LC_ALL=C sort

sed '/^allow = /d; s/module = demo::api/module = demo::all/' src/api.zgen > src/all.zgen
printf '#define FORCED_PREINCLUDE 5\n' > include/preincluded.h

cat > project.zproj <<'EOF'
[project]
name = demo
output = demo

[build]
include_dirs = include
cflags = -include include/preincluded.h
EOF
cat > src/main.z <<'EOF'
import api as a;
cdep "stdio.h";

int c::main() {
    c::Point point = a::POINT;
    c::Point direct = c::POINT;
    c::printf("%d %s %d %d %d\n", a::LIMIT, a::STRINGIFY(hello), a::ADD(3, 5), point.x, direct.x);
    return 0;
}
EOF
"$ZC" build . --backend="$BACKEND" -j2 > build.log 2>&1 || { cat build.log; exit 1; }
sed -n 's/^#Xdefine \([A-Za-z0-9_]*\).*/\1/p' build/_gen/all.z | LC_ALL=C sort
sed 's/^cflags = /&-P /' project.zproj > no-markers.zproj
if "$ZC" build no-markers.zproj --backend="$BACKEND" -j2 > no-markers.log 2>&1 ||
    ! grep -Fq 'bindgen.import_macros requires C preprocessor line markers' no-markers.log; then
    cat no-markers.log
    exit 1
fi
[ "$BACKEND" != c ] || make -s -C build/c OUTDIR=.. > make.log 2>&1 || { cat make.log; exit 1; }
./build/demo

# A macro naming a function-pointer variable (a GLAD-style loader) gets the
# pointer type's signature as its documentation.
cat > include/loader.h <<'EOF'
typedef int (*PFNADDPROC)(int first, int second);
extern PFNADDPROC loader_add;
#define loaderAdd loader_add
EOF
cat > src/loader.zgen <<'EOF'
[bindgen]
module = demo::loader
headers = loader.h
include_dirs = include
import_macros = true
allow = loaderAdd
EOF
"$ZC" bindgen src/loader.zgen --stdout | grep -B1 '^#Xdefine loaderAdd'
