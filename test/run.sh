#!/usr/bin/env bash
# zc test harness.
#
#   test/run.sh [options] [filter...]
#
# Options:
#   --zc=PATH          compiler under test (default: build/zc)
#   --backends="..."   backends to test (default: "native llvm c")
#   ZSTD_BACKEND=NAME  (env) backend used to build the shared standard library (default: zc's default)
#   -j N, --jobs=N     parallel jobs (default: nproc)
#   --bless            write actual output to .out/.err/expected.* files
#   --selfhost         also check the self-host fixpoint (stage2 == stage3)
#   --no-lsp           skip the language-server test
#   --keep             keep the work directory
#   -v, --verbose      print the log of every failure
#   --triple=T         cross-compile every test for target T (script tests are skipped)
#   --cc=CC            C compiler/linker for --triple (e.g. aarch64-linux-gnu-gcc)
#   --runner="CMD"     runs the test executables (e.g. "qemu-aarch64 -L /usr/aarch64-linux-gnu")
#   --opt=N            build everything with -ON (0-3, s, fast)
#
# Filters are substrings matched against test names ("cases/enum", "regressions").
#
# Test kinds:
#   test/cases/NAME.z     single-file program. Expected stdout in NAME.out; for tests that
#                         must fail to build, the lines of NAME.err must all appear in the output
#                         (NAME.BACKEND.err, if present, replaces NAME.err for that backend).
#                         Lines of NAME.warn, if present, must appear in a successful build's output.
#                         Pointer values (0x + 6 or more hex digits) are replaced by 0xADDR.
#                         Directives in `// @key: value` comments:
#                           @backends: llvm c     only these backends
#                           @libs: -lm            linked libraries
#                           @cflags: -O2          project cflags (e.g. an optimization level)
#                           @exit: N              expected exit status (default 0)
#                           @error                the build must fail (checked against NAME.err)
#                           @operators            the project may define operator overloads
#                           @implicit_casts       the project may define implicit conversions
#                           @lp64                 output assumes 64-bit long and pointers
#                                                 (skipped for 32-bit --triple targets)
#   test/NAME/test.conf   project test (key = value):
#                           kind = run | build | error | unit | script | ztest
#                           (ztest: `zc test`; expected.out is the test runner's output,
#                            and a normal `zc build` must also succeed)
#                           depends = otherproj   projects in test/ that are built first
#                           backends = llvm c
#                           lp64 = true           (as @lp64)
#                           exit = N
#                         Expected stdout is expected.out, expected error lines are expected.err.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
ZC=$ROOT/build/zc
BACKENDS="native llvm c"
JOBS=$(nproc 2>/dev/null || echo 4)
BLESS=0 SELFHOST=0 LSP=1 KEEP=0 VERBOSE=0
TRIPLE= XCC= RUNNER= OPT=
FILTERS=()
while [ $# -gt 0 ]; do
    case "$1" in
        --zc=*) ZC=${1#--zc=} ;;
        --backends=*) BACKENDS=${1#--backends=} ;;
        --jobs=*) JOBS=${1#--jobs=} ;;
        -j) shift; JOBS=$1 ;;
        --bless) BLESS=1 ;;
        --selfhost) SELFHOST=1 ;;
        --no-lsp) LSP=0 ;;
        --keep) KEEP=1 ;;
        -v|--verbose) VERBOSE=1 ;;
        --triple=*) TRIPLE=${1#--triple=} ;;
        --cc=*) XCC=${1#--cc=} ;;
        --runner=*) RUNNER=${1#--runner=} ;;
        --opt=*) OPT=${1#--opt=} ;;
        -h|--help) sed -n '2,/^set -u/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
        -*) echo "unknown option: $1" >&2; exit 2 ;;
        *) FILTERS+=("$1") ;;
    esac
    shift
done
ZC=$(realpath "$ZC")
[ -x "$ZC" ] || { echo "compiler not found: $ZC" >&2; exit 2; }
WORK=$(mktemp -d "${TMPDIR:-/tmp}/zc-tests.XXXXXX")
# Cross builds keep the plain build/ layout (zc defaults to build/<triple>).
XFLAGS="${TRIPLE:+--triple=$TRIPLE --out-dir=build} ${XCC:+--cc=$XCC} ${OPT:+-O$OPT}"
export ROOT ZC WORK BLESS XFLAGS RUNNER TRIPLE XCC

if [ -t 1 ]; then RED=$'\e[31m' GREEN=$'\e[32m' YELLOW=$'\e[33m' BOLD=$'\e[1m' RESET=$'\e[0m'
else RED= GREEN= YELLOW= BOLD= RESET=; fi

selected() {
    [ ${#FILTERS[@]} -eq 0 ] && return 0
    local f; for f in "${FILTERS[@]}"; do [[ "$1" == *"$f"* ]] && return 0; done
    return 1
}

# Noise from system headers that every backend prints.
filter_log() { grep -v 'attribute__\|previous definition' || true; }
export -f filter_log

conf_get() { # file key
    [ -f "$1" ] || return 0
    sed -n "s/^[[:space:]]*$2[[:space:]]*=[[:space:]]*//p" "$1" | head -1
}
directive() { # file key
    sed -n "s|^[[:space:]]*//[[:space:]]*@$2\(:[[:space:]]*\(.*\)\)\{0,1\}\$|\2|p" "$1" | head -1
}
has_directive() { grep -q "^[[:space:]]*//[[:space:]]*@$2\b" "$1"; }
export -f conf_get directive has_directive

# Compare actual output with an expectation file. mode: exact | lines
check_expect() { # expected actual mode label
    local expected=$1 actual=$2 mode=$3
    if [ "$BLESS" = 1 ]; then
        if [ "$mode" = exact ]; then
            if [ -s "$actual" ] || [ -f "$expected" ]; then cp "$actual" "$expected"; fi
        else
            grep -E '(^|: )(error|warning): ' "$actual" | head -3 > "$expected"
        fi
        return 0
    fi
    if [ "$mode" = exact ]; then
        if [ -f "$expected" ]; then
            diff -u "$expected" "$actual" > "$actual.diff" || { echo "stdout differs from $(basename "$expected"):"; cat "$actual.diff"; return 1; }
        elif [ -s "$actual" ]; then
            echo "unexpected stdout (no $(basename "$expected")):"; head -20 "$actual"; return 1
        fi
    else
        [ -f "$expected" ] || { echo "missing $(basename "$expected")"; return 1; }
        local line
        while IFS= read -r line; do
            [ -z "$line" ] && continue
            grep -qF -- "$line" "$actual" || { echo "expected output line not found: $line"; return 1; }
        done < "$expected"
    fi
    return 0
}
export -f check_expect

# Runs one executable, checks stdout and the exit status.
run_and_check() { # exe dir expected_out expected_exit
    local exe=$1 dir=$2 out=$3 code=$4 rc
    (cd "$dir" && LD_LIBRARY_PATH="$dir/build:${LD_LIBRARY_PATH:-}" timeout 30 $RUNNER "$exe" > "$dir/stdout.txt" 2> "$dir/stderr.txt"); rc=$?
    if [ "$rc" != "$code" ]; then
        echo "exit status $rc, expected $code"; echo "--- stdout"; head -20 "$dir/stdout.txt"; echo "--- stderr"; head -20 "$dir/stderr.txt"; return 1
    fi
    # Pointer values differ between runs.
    sed -i -E 's/0x[0-9a-f]{6,}/0xADDR/g' "$dir/stdout.txt"
    check_expect "$out" "$dir/stdout.txt" exact
}
export -f run_and_check

run_case() { # name backend
    local name=$1 be=$2 src=$ROOT/test/cases/$1.z
    local dir=$WORK/$be/cases/$name
    mkdir -p "$dir/src"
    cp "$src" "$dir/src/main.z"
    local libs; libs=$(directive "$src" libs)
    local cflags; cflags=$(directive "$src" cflags)
    cat > "$dir/project.zproj" <<EOF
[project]
name = t
target = exe
output = t

[build]
src = src
out = build
lib_dirs = $WORK/zstd/build
libs = $libs
${cflags:+cflags = $cflags}
$(has_directive "$src" operators && echo "operators = true")
$(has_directive "$src" implicit_casts && echo "implicit_casts = true")
EOF
    (cd "$dir" && "$ZC" build . --backend="$be" $XFLAGS 2>&1 | filter_log) > "$dir/build.log"
    if has_directive "$src" error; then
        if grep -q "^Build complete" "$dir/build.log"; then echo "build succeeded, but an error was expected"; return 1; fi
        local errf="$ROOT/test/cases/$name.err"
        [ -f "$ROOT/test/cases/$name.$be.err" ] && errf="$ROOT/test/cases/$name.$be.err"
        check_expect "$errf" "$dir/build.log" lines || { cat "$dir/build.log"; return 1; }
        return 0
    fi
    grep -q "^Build complete" "$dir/build.log" || { echo "build failed:"; cat "$dir/build.log"; return 1; }
    if [ "$be" = c ] && ! c_make "$dir/build" "$dir/build.log"; then echo "C compile failed:"; tail -30 "$dir/build.log"; return 1; fi
    if [ -f "$ROOT/test/cases/$name.warn" ]; then
        check_expect "$ROOT/test/cases/$name.warn" "$dir/build.log" lines || { cat "$dir/build.log"; return 1; }
    fi
    local code; code=$(directive "$src" exit); code=${code:-0}
    run_and_check "$dir/build/t" "$dir" "$ROOT/test/cases/$name.out" "$code"
}
export -f run_case

# Copies a project and its dependencies into a private tree, so jobs never share build dirs.
stage_project() { # name backend -> prints dir
    local name=$1 be=$2 tree=$WORK/$be/projects/$1
    mkdir -p "$tree/test"
    ln -sfn "$WORK/zstd" "$tree/zstd"
    local dep
    for dep in $(conf_get "$ROOT/test/$name/test.conf" depends) "$name"; do
        [ -d "$tree/test/$dep" ] || { cp -r "$ROOT/test/$dep" "$tree/test/$dep"; rm -rf "$tree/test/$dep/build"; }
    done
    echo "$tree/test/$name"
}
export -f stage_project

# The C backend writes C sources and a Makefile to <out>/c; compile them into <out>.
c_make() { # outdir log
    [ -f "$1/c/Makefile" ] || return 0
    make -s -C "$1/c" -j2 OUTDIR=.. ${XCC:+"CC=$XCC"} >> "$2" 2>&1
}
export -f c_make

build_project() { # dir backend log
    (cd "$1" && "$ZC" build . --backend="$2" $XFLAGS 2>&1 | filter_log) > "$3"
    grep -q "^Build complete" "$3" || return 1
    [ "$2" != c ] || c_make "$1/build" "$3"
}
export -f build_project

run_unit() { # name backend
    local name=$1 be=$2 dir=$WORK/$be/unit/$1
    mkdir -p "$dir/src"
    cp -r "$ROOT"/src/. "$dir/src/"
    rm "$dir/src/main.z"; cp "$ROOT/test/$name/src/main.z" "$dir/src/main.z"
    # Link the prebuilt stdlib instead of rebuilding a path dep per unit test (parallel rebuilds race).
    sed -e "/^lib_dirs/d" -e "/^\[deps\]/d" -e "/^z *= *path:/d" -e "s#^\[build\]#&\nlib_dirs = $WORK/zstd/build#" \
        -e "s#^output.*#output = unit#" "$ROOT/project.zproj" > "$dir/project.zproj"
    build_project "$dir" "$be" "$dir/build.log" || { echo "build failed:"; tail -30 "$dir/build.log"; return 1; }
    run_and_check "$dir/build/unit" "$dir" "$ROOT/test/$name/expected.out" 0
}
export -f run_unit

run_project() { # name backend
    local name=$1 be=$2 conf=$ROOT/test/$1/test.conf
    local kind; kind=$(conf_get "$conf" kind); kind=${kind:-run}
    [ "$kind" = unit ] && { run_unit "$name" "$be"; return; }
    local dir; dir=$(stage_project "$name" "$be")
    if [ "$kind" = script ]; then
        (cd "$dir" && BACKEND=$be timeout 300 bash ./run.sh "$ZC" "$(conf_get "$conf" triple)" "$(conf_get "$conf" cc)" 2>&1 | filter_log) > "$dir/stdout.txt"
        check_expect "$ROOT/test/$name/expected.out" "$dir/stdout.txt" exact
        return
    fi
    local dep
    for dep in $(conf_get "$conf" depends); do
        build_project "$dir/../$dep" "$be" "$dir/../$dep/build.log" || { echo "dependency $dep failed:"; tail -30 "$dir/../$dep/build.log"; return 1; }
    done
    if [ "$kind" = error ]; then
        build_project "$dir" "$be" "$dir/build.log" && { echo "build succeeded, but an error was expected"; return 1; }
        check_expect "$ROOT/test/$name/expected.err" "$dir/build.log" lines || { cat "$dir/build.log"; return 1; }
        return 0
    fi
    build_project "$dir" "$be" "$dir/build.log" || { echo "build failed:"; tail -40 "$dir/build.log"; return 1; }
    [ "$kind" = build ] && return 0
    local output; output=$(sed -n 's/^[[:space:]]*output[[:space:]]*=[[:space:]]*//p' "$dir/project.zproj" | head -1)
    local code; code=$(conf_get "$conf" exit)
    if [ "$kind" = ztest ]; then
        # Build only; the test binary is run below so its output can be compared.
        (cd "$dir" && "$ZC" test . --backend="$be" $XFLAGS --no-run 2>&1 | filter_log) > "$dir/test-build.log"
        grep -q "^Build complete" "$dir/test-build.log" || { echo "test build failed:"; tail -40 "$dir/test-build.log"; return 1; }
        if [ "$be" = c ] && ! c_make "$dir/build/test" "$dir/test-build.log"; then echo "C compile failed:"; tail -30 "$dir/test-build.log"; return 1; fi
        run_and_check "$dir/build/test/$output-test" "$dir" "$ROOT/test/$name/expected.out" "${code:-0}"
        return
    fi
    run_and_check "$dir/build/$output" "$dir" "$ROOT/test/$name/expected.out" "${code:-0}"
}
export -f run_project

run_job() { # kind name backend
    local kind=$1 name=$2 be=$3 id
    id=$(echo "$be.$kind.$name" | tr '/' '_')
    if "run_$kind" "$name" "$be" > "$WORK/results/$id.log" 2>&1; then
        echo pass > "$WORK/results/$id.status"
    else
        echo fail > "$WORK/results/$id.status"
    fi
}
export -f run_job

# 32-bit targets (long and pointers are 4 bytes) skip @lp64 tests.
ILP32=0
case "$TRIPLE" in
    i[3-6]86*|arm-*|armv*|armel*|armhf*|thumb*|wasm32*|riscv32*) ILP32=1 ;;
esac

mkdir -p "$WORK/results"
JOBLIST=$WORK/jobs.txt
: > "$JOBLIST"
for be in $BACKENDS; do
    for f in "$ROOT"/test/cases/*.z; do
        [ -e "$f" ] || continue
        name=$(basename "$f" .z)
        selected "cases/$name" || continue
        only=$(directive "$f" backends)
        if [ -n "$only" ] && [[ " $only " != *" $be "* ]]; then continue; fi
        if [ $ILP32 = 1 ] && has_directive "$f" lp64; then continue; fi
        echo "case $name $be" >> "$JOBLIST"
    done
    for conf in "$ROOT"/test/*/test.conf; do
        [ -e "$conf" ] || continue
        name=$(basename "$(dirname "$conf")")
        selected "$name" || continue
        only=$(conf_get "$conf" backends)
        if [ -n "$only" ] && [[ " $only " != *" $be "* ]]; then continue; fi
        if [ -n "$TRIPLE" ] && [ "$(conf_get "$conf" kind)" = script ]; then continue; fi
        if [ $ILP32 = 1 ] && [ "$(conf_get "$conf" lp64)" = true ]; then continue; fi
        echo "project $name $be" >> "$JOBLIST"
    done
done

echo "${BOLD}zc tests${RESET}: $ZC"
echo "backends: $BACKENDS, jobs: $JOBS, work: $WORK${TRIPLE:+, target: $TRIPLE}"

# The standard library is built once with the compiler under test and shared by every job.
cp -r "$ROOT/zstd" "$WORK/zstd"; rm -rf "$WORK/zstd/build"
if ! (cd "$WORK/zstd" && "$ZC" build . ${ZSTD_BACKEND:+--backend=$ZSTD_BACKEND} $XFLAGS 2>&1 | filter_log) > "$WORK/zstd.log" || ! grep -q "^Build complete" "$WORK/zstd.log"; then
    echo "${RED}FAIL${RESET} building zstd:"; tail -30 "$WORK/zstd.log"; exit 1
fi

total=$(wc -l < "$JOBLIST")
echo "running $total tests ..."
xargs -P "$JOBS" -L 1 bash -c 'run_job "$0" "$1" "$2"' < "$JOBLIST"

failed=0 passed=0
FAILED_IDS=()
while read -r kind name be; do
    id=$(echo "$be.$kind.$name" | tr '/' '_')
    if [ "$(cat "$WORK/results/$id.status" 2>/dev/null)" = pass ]; then
        passed=$((passed + 1))
    else
        failed=$((failed + 1)); FAILED_IDS+=("$id")
        echo "${RED}FAIL${RESET} [$be] $( [ "$kind" = case ] && echo "cases/" )$name"
        if [ "$VERBOSE" = 1 ]; then sed 's/^/    /' "$WORK/results/$id.log" | head -60; fi
    fi
done < "$JOBLIST"

if [ "$LSP" = 1 ] && selected lsp && command -v node > /dev/null; then
    if (cd "$ROOT" && node test/lsp.mjs "$ZC") > "$WORK/lsp.log" 2>&1; then passed=$((passed + 1))
    else failed=$((failed + 1)); echo "${RED}FAIL${RESET} lsp"; sed 's/^/    /' "$WORK/lsp.log" | head -40; fi
fi

if [ "$SELFHOST" = 1 ]; then
    prev=$ZC ok=1
    for stage in s1 s2 s3; do
        d=$WORK/selfhost/$stage
        mkdir -p "$d"; cp -r "$ROOT/src" "$ROOT/project.zproj" "$d/"
        sed -i -e "/^lib_dirs/d" -e "/^\[deps\]/d" -e "/^z *= *path:/d" -e "s#^\[build\]#&\nlib_dirs = $WORK/zstd/build#" "$d/project.zproj"
        if ! build_project "$d" llvm "$d/build.log"; then ok=0; echo "${RED}FAIL${RESET} selfhost $stage:"; tail -20 "$d/build.log"; break; fi
        prev=$d/build/zc ZC=$prev
    done
    if [ $ok = 1 ] && cmp -s "$WORK/selfhost/s2/build/zc" "$WORK/selfhost/s3/build/zc"; then passed=$((passed + 1))
    else failed=$((failed + 1)); [ $ok = 1 ] && echo "${RED}FAIL${RESET} selfhost: stage 2 and stage 3 differ"; fi
fi

if [ "$VERBOSE" = 0 ] && [ $failed -gt 0 ] && [ ${#FAILED_IDS[@]} -gt 0 ]; then
    echo; echo "first failure (${FAILED_IDS[0]}):"; sed 's/^/    /' "$WORK/results/${FAILED_IDS[0]}.log" | head -40
    echo "(use -v to see every failure)"
fi
echo
if [ $failed = 0 ]; then echo "${GREEN}${BOLD}all $passed tests passed${RESET}"
else echo "${RED}${BOLD}$failed failed${RESET}, $passed passed"; fi
if [ "$KEEP" = 1 ] || [ $failed -gt 0 ]; then echo "work directory: $WORK"; else rm -rf "$WORK"; fi
[ $failed = 0 ]
