#!/usr/bin/env bash
set -eu
ZC=$(realpath "$1")
cd "$(dirname "$0")"
mkdir -p include src

cat > include/lib.h <<'EOF'
#include <stdint.h>
typedef unsigned int LIBenum;
typedef struct LIBpoint { int x; int y; } LIBpoint;
typedef struct LIBhidden { int v; } LIBhidden;
typedef struct LIBunused { int u; } LIBunused;
typedef struct LIBdenied { int d; } LIBdenied;
static inline int libAdd(int a, int b);
static inline int libAdd(int a, int b) { return a + b; }
static inline LIBenum libKind(void);
static inline LIBenum libKind(void) { return 7u; }
static inline int libPointSum(LIBpoint *p);
static inline int libPointSum(LIBpoint *p) { return p->x + p->y; }
static inline int libHiddenValue(LIBhidden *h);
static inline int libHiddenValue(LIBhidden *h) { return h->v; }
static inline uint32_t libWide(uint32_t v);
static inline uint32_t libWide(uint32_t v) { return v * 2u; }
static inline int libDefault(void);
static inline int libDefault(void) { return 11; }
static inline int libIn(void);
static inline int libIn(void) { return 12; }
static inline int libSkipMe(void);
static inline int libSkipMe(void) { return 0; }
static inline int libDenied(LIBdenied *d);
static inline int libDenied(LIBdenied *d) { return d->d; }
static inline int extraOne(void);
static inline int extraOne(void) { return 1; }
static inline int extraOther(void);
static inline int extraOther(void) { return 2; }
static inline int otherThing(void);
static inline int otherThing(void) { return 3; }
#define LIB_LIMIT 40
#define LIB_2D 2
#define LIB_int 5
#define glxSquare(x) ((x) * (x))
EOF
cat > src/lib.zgen <<'EOF'
[bindgen]
module = lib
headers = lib.h
include_dirs = include
import_macros = true
allow = ^lib[A-Z], ^LIB_, ^glx
allow = ^extra(One|Other){1,1}$
deny = Skip, ^libSkip, ^(LIB|lib)[Dd]enied
strip_fn_prefix = lib, extra
strip_type_prefix = LIB
strip_macro_prefix = LIB_
rename = ^glx([A-Z]) -> \l$1
rename = ^extraOther$ -> one
EOF

"$ZC" bindgen src/lib.zgen --stdout > gen.z
grep -E '^(typedef|struct|#Xdefine|[A-Za-z].*\) \{$)' gen.z

cat > project.zproj <<'EOF'
[project]
name = demo
output = demo

[build]
include_dirs = include
EOF
cat > src/main.z <<'EOF'
import lib;
cdep "stdio.h";

int c::main() {
    lib::Point p = {3, 4};
    lib::Enum kind = lib::kind();
    uint32_t wide = lib::wide(21);
    c::printf("%d %u %d %u\n", lib::add(1, 2), kind, lib::pointSum(&p), wide);
    c::printf("%d %d %d %d %d %d\n", lib::libDefault(), lib::libIn(), lib::LIMIT, lib::LIB_2D, lib::LIB_int, lib::square(6));
    c::printf("%d %d\n", lib::one(), lib::extraOther());
    c::LIBunused unused = {9};
    c::printf("%d\n", unused.u);
    return 0;
}
EOF
"$ZC" build . --backend="$BACKEND" -j2 > build.log 2>&1 || { cat build.log; exit 1; }
[ "$BACKEND" != c ] || make -s -C build/c OUTDIR=.. > make.log 2>&1 || { cat make.log; exit 1; }
./build/demo
