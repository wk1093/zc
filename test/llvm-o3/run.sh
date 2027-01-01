#!/usr/bin/env bash
set -euo pipefail

build() {
    local out=$1
    shift
    if ! "$ZC" build . --backend=llvm --triple="$TRIPLE" --cc="$CC" --out-dir="$out" "$@" > "$out.log" 2>&1; then
        cat "$out.log"
        exit 1
    fi
    "$out/llvm_o3"
    objdump -d --disassemble=hold "$out/obj/main.o" > "$out.hold"
}

ZC=$1 TRIPLE=$2 CC=$3
build out-o2 -O2 --emit-llvm
build out-o3 -O3 --emit-llvm

# -O3 gives local functions a fastcc `.fast` entry.
test "$(grep -c 'fastcc' out-o2/obj/main.ll || true)" -eq 0
grep -q 'define internal fastcc void @.*packet.*\.fast(ptr noalias sret' out-o3/obj/main.ll
grep -q 'call fastcc i64 @.*mix.*\.fast(' out-o3/obj/main.ll
# The address-taken C entry stays, as a wrapper; `mix` gets no wrapper.
nm out-o3/llvm_o3 | grep -q 'packet.*PllllE$'
test "$(grep -c 'define.*mix[^.]*(' out-o3/obj/main.ll || true)" -eq 0

# IPRA: `hold` keeps `y` in a register the callee does not clobber.
grep -q 'push.*%rbx' out-o2.hold
test "$(grep -cE 'push +%(rbx|r1[2-5])' out-o3.hold || true)" -eq 0

# The same through the llc fallback.
if command -v llc > /dev/null; then
    ZC_LLVM_USE_LLC=1 build out-llc -O3
    test "$(grep -cE 'push +%(rbx|r1[2-5])' out-llc.hold || true)" -eq 0
fi
echo "fastcc entries, wrappers and IPRA verified"
