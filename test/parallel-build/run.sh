#!/bin/bash
# Parallel builds: dependency order, output order, errors and -j validation.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
rm -rf build src && mkdir -p src/util
imports=""; sum=""
for i in $(seq 1 12); do
    printf 'int leaf%d() { return %d; }\n' "$i" "$i" > "src/leaf$i.z"
    imports="${imports}import pb::leaf$i;\n"; sum="${sum} + leaf$i::leaf$i()"
done
# util::mid waits for two leaves; main waits for everything.
printf 'import pb::leaf1;\nimport pb::leaf2;\nint mid() { return leaf1::leaf1() * 100 + leaf2::leaf2(); }\n' > src/util/mid.z
printf "${imports}import pb::util::mid;\nimport z::io;\nint c::main() { io::printf(\"%%d\\\\n\", mid::mid()${sum}); return 0; }\n" > src/main.z
build() {
    "$ZC" build . --backend=$BACKEND "$@" 2>&1 | grep -v '^  \|^Building\|^C sources' | sed 's#^Build complete: build/c$#Build complete: build/pb#'
    [ "$BACKEND" != c ] || [ ! -f build/c/Makefile ] || make -s -C build/c OUTDIR=.. > /dev/null 2>&1
}
echo "== -j 8"; build -j 8; ./build/pb
rm -rf build
echo "== -j1"; build -j1; ./build/pb
rm -rf build
echo "== default"; build; ./build/pb
# Workers started as `zc --zc-build-worker JOB` (how Windows builds in parallel).
rm -rf build
echo "== exec workers"; ZC_BUILD_WORKERS=exec build -j 8; ./build/pb
[ -e build/.zc-jobs ] && echo "job files left behind"
printf 'int leaf3() { return y; }\n' > src/leaf3.z
printf 'int leaf9() { return x; }\n' > src/leaf9.z
build -j 8 > parallel.txt; build -j1 > serial.txt
echo "== errors"; cat parallel.txt
cmp -s parallel.txt serial.txt && echo "same output with -j1"
ZC_BUILD_WORKERS=exec build -j 8 > exec.txt
cmp -s exec.txt serial.txt && echo "same output with exec workers"
rm -f parallel.txt serial.txt exec.txt
echo "== bad counts"
build -j 0; build --jobs=x; build -j
