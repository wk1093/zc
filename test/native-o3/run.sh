#!/usr/bin/env bash
set -euo pipefail

for level in 2 3; do
    out="out-o$level"
    # Keep the calls visible to the backend rather than allowing ZIR inlining.
    if ! ZC_XMOD=1 ZC_NO_NATIVE_OPT=1 "$1" build . --backend=native "-O$level" \
        --triple="$2" --cc="$3" --out-dir="$out" > "$out.log" 2>&1; then
        cat "$out.log"
        exit 1
    fi
    "$out/native_o3"
    nm "$out/native_o3" > "$out.symbols"
    objdump -d --disassemble=hold "$out/native_o3" > "$out.hold"
done

test "$(grep -c '\.fast$' out-o2.symbols || true)" -eq 0
grep -q 'packet.*\.fast$' out-o3.symbols
grep -q 'seventh.*\.fast$' out-o3.symbols
grep -q 'push.*%rbx' out-o2.hold
test "$(grep -c 'push.*%rbx' out-o3.hold || true)" -eq 0
objdump -d --disassemble=hold_indirect out-o3/native_o3 > out-o3.hold_indirect
grep -q 'push.*%rbx' out-o3.hold_indirect
# tail calls, frameless leaves, and fast-only functions (the C name labels the fast code)
objdump -d --disassemble=tail_entry out-o3/native_o3 > out-o3.tail
grep -q 'jmp.*nested' out-o3.tail
test "$(grep -c 'call' out-o3.tail || true)" -eq 0
objdump -d --disassemble=pure_leaf out-o3/native_o3 > out-o3.leaf
test "$(grep -c 'push.*%rbp' out-o3.leaf || true)" -eq 0
objdump -d --disassemble=pure_leaf out-o2/native_o3 | grep -q 'push.*%rbp'
nested=$(grep ' t .*nestedlPlE$' out-o3.symbols | cut -d' ' -f1)
test -n "$nested"
grep -q "^$nested t .*nestedlPlE\.fast$" out-o3.symbols
# by-value aggregates: small ones in registers, read-only large ones by reference
objdump -d --disassemble=big_calls out-o3/native_o3 > out-o3.big
test "$(grep -c 'call.*sum_big' out-o3.big)" -eq 1
# cross-module: hidden fast entries, a C-ABI alias, and IPRA across the call
cross=$(grep -o ' T .*F5cross[^.]*$' out-o3.symbols | cut -d' ' -f3)
spread=$(grep -o ' T .*cross_spread[^.]*$' out-o3.symbols | cut -d' ' -f3)
test -n "$cross" && test -n "$spread"
objdump -d --disassemble="$cross" out-o3/native_o3 > out-o3.cross
objdump -d --disassemble="$spread" out-o3/native_o3 > out-o3.spread
grep -q 'call.*remote.*scale' out-o3.cross
test "$(grep -c 'push.*%rbx' out-o3.cross || true)" -eq 0
grep -q 'spread.*\.fast>' out-o3.spread
readelf -sW out-o3/obj/remote.o | grep 'spread.*\.fast$' | grep -q HIDDEN
grep -q 'spread' out-o3/obj/remote.o.ipra

if ! ZC_ZIR_VERIFY=1 "$1" build . --backend=native -O3 --triple="$2" --cc="$3" \
    --out-dir=out-spec > out-spec.log 2>&1; then
    cat out-spec.log
    exit 1
fi
out-spec/native_o3
nm out-spec/obj/main.o > out-spec.symbols
test "$(grep 'select_path.*\.spec\.' out-spec.symbols | grep -vc '\.fast$')" -eq 1
echo "fast direct calls, C-ABI callback, transitive IPRA, and specialization verified"
