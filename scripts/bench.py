#!/usr/bin/env python3
"""Benchmark zc by compiling zc itself across backends (native, llvm, c) and -O levels.

Measures:
  - compile : cold wall time to build `zc` itself (zc + cc for the C backend)
  - Ir      : Valgrind Callgrind instructions read when running the built `zc` on a static workload
  - .text   : .text section size of the built `zc` binary (via `size`)
  - binary  : total file size of the built `zc` binary
  - run     : wall time (no valgrind) of the built `zc` running the same static workload

By default compares the working tree compiler against `HEAD` (last commit),
building both compilers cleanly in a temporary directory (no `.git/` writes).

Usage:
    python3 scripts/bench.py                          # working tree vs HEAD
    python3 scripts/bench.py --no-baseline            # working tree only
    python3 scripts/bench.py --backends native,llvm   # subset of backends
    python3 scripts/bench.py --opt -O0,-O2,-O3        # subset of -O flags
    python3 scripts/bench.py --no-callgrind           # skip Valgrind Ir (fast)
    python3 scripts/bench.py --save base.json
    python3 scripts/bench.py --compare base.json
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time

REPO_ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SKIP_DIRS = {"build", ".git", "dist", "node_modules", "zregistry"}


def run_cmd(cmd, cwd=None, env=None, check=True):
    t0 = time.perf_counter()
    res = subprocess.run(cmd, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    dt = (time.perf_counter() - t0) * 1000.0
    if check and res.returncode != 0:
        raise RuntimeError(f"command failed ({res.returncode}): {' '.join(cmd)}\n{res.stderr}\n{res.stdout}")
    return dt, res


def copy_zc_tree(dst):
    """Copy working tree sources needed to build zstd + zc (excluding build artifacts)."""
    os.makedirs(dst, exist_ok=True)
    for name in ("project.zproj", "zc.lock"):
        src = os.path.join(REPO_ROOT, name)
        if os.path.isfile(src):
            shutil.copy2(src, os.path.join(dst, name))
    for sub in ("src", "zstd"):
        src_sub = os.path.join(REPO_ROOT, sub)
        dst_sub = os.path.join(dst, sub)
        shutil.copytree(
            src_sub,
            dst_sub,
            ignore=lambda d, names: [n for n in names if n in SKIP_DIRS],
        )


def extract_head_tree(dst):
    os.makedirs(dst, exist_ok=True)
    arch = subprocess.Popen(["git", "archive", "HEAD"], cwd=REPO_ROOT, stdout=subprocess.PIPE)
    untar = subprocess.Popen(["tar", "-x", "-C", dst], stdin=arch.stdout)
    arch.stdout.close()
    if untar.wait() != 0 or arch.wait() != 0:
        raise RuntimeError("failed to extract HEAD via git archive")


def text_section_size(bin_path):
    if not os.path.isfile(bin_path):
        return 0
    res = subprocess.run(["size", bin_path], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    if res.returncode != 0:
        return 0
    lines = res.stdout.strip().splitlines()
    if len(lines) < 2:
        return 0
    try:
        return int(lines[1].split()[0])
    except (IndexError, ValueError):
        return 0


def parse_callgrind_ir(cg_path):
    """Parse total Ir (instructions read) from a callgrind output file."""
    if not os.path.isfile(cg_path):
        return 0
    with open(cg_path, "r", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            if line.startswith("summary:"):
                parts = line.split()
                if len(parts) >= 2:
                    return int(parts[1])
    return 0


def parse_callgrind_stderr_ir(stderr):
    """Fallback parser for valgrind --trace-children=yes summary lines."""
    total = 0
    for m in re.finditer(r"I\s+refs:\s+([\d,]+)", stderr):
        total += int(m.group(1).replace(",", ""))
    return total


def find_c_binary(proj_dir):
    for cand in (
        os.path.join(proj_dir, "build", "c", "zc"),
        os.path.join(proj_dir, "build", "zc"),
    ):
        if os.path.isfile(cand):
            return cand
    c_dir = os.path.join(proj_dir, "build", "c")
    if os.path.isdir(c_dir):
        for fn in os.listdir(c_dir):
            p = os.path.join(c_dir, fn)
            if fn == "zc" and os.path.isfile(p):
                return p
    return ""


def make_ir_workload(dst):
    """Copy a fresh static zstd project for the Callgrind Ir workload."""
    if os.path.exists(dst):
        shutil.rmtree(dst)
    shutil.copytree(
        os.path.join(REPO_ROOT, "zstd"),
        dst,
        ignore=lambda d, names: [n for n in names if n in SKIP_DIRS],
    )


def measure_ir_and_run(zc_bin, zstd_dir, work_dir, use_callgrind, ir_backend, ir_opt):
    """Run the compiled `zc_bin` on a static cold zstd build (-j1) to measure Ir & runtime."""
    env = os.environ.copy()
    if zstd_dir:
        env["ZC_LIB_DIR"] = zstd_dir

    # Wall time (no valgrind)
    wl_run = os.path.join(work_dir, "wl_run")
    make_ir_workload(wl_run)
    run_ms, _ = run_cmd(
        [zc_bin, "build", wl_run, "-j1", f"--backend={ir_backend}", ir_opt],
        env=env,
    )
    shutil.rmtree(wl_run, ignore_errors=True)

    ir = None
    if use_callgrind:
        wl_cg = os.path.join(work_dir, "wl_cg")
        make_ir_workload(wl_cg)
        cg_out = os.path.join(work_dir, "callgrind.out")
        if os.path.exists(cg_out):
            os.remove(cg_out)
        # Note: -j1 keeps module compilation in-process; --trace-children=yes
        # captures the linker/cc child processes as well? Wait: we want the
        # compiled `zc` binary's own Ir, not gcc/ld! So trace ONLY `zc` itself.
        cmd = [
            "valgrind",
            "--tool=callgrind",
            f"--callgrind-out-file={cg_out}",
            "--quiet",
            zc_bin,
            "build",
            wl_cg,
            "-j1",
            f"--backend={ir_backend}",
            ir_opt,
        ]
        _, res = run_cmd(cmd, env=env)
        ir = parse_callgrind_ir(cg_out)
        if not ir:
            ir = parse_callgrind_stderr_ir(res.stderr)
        shutil.rmtree(wl_cg, ignore_errors=True)
        if os.path.exists(cg_out):
            os.remove(cg_out)

    return run_ms, ir


def bench_one(driver_zc, src_template, work_root, label, backend, opt, jobs, use_callgrind, ir_backend, ir_opt):
    tag = f"{label}_{backend}_{opt.lstrip('-')}"
    proj_dir = os.path.join(work_root, tag)
    if os.path.exists(proj_dir):
        shutil.rmtree(proj_dir)
    shutil.copytree(src_template, proj_dir)

    # First build zstd with the same (backend, opt) so zc links cleanly against it.
    zstd_dir = os.path.join(proj_dir, "zstd")
    zstd_build = os.path.join(zstd_dir, "build")
    try:
        zstd_zc_ms, _ = run_cmd(
            [driver_zc, "build", zstd_dir, f"-j{jobs}", f"--backend={backend}", opt]
        )
        zstd_c_ms = 0.0
        if backend == "c":
            zstd_c_dir = os.path.join(zstd_build, "c")
            zstd_c_ms, _ = run_cmd(["make", "-C", zstd_c_dir, f"-j{jobs}"])
            # zc linking expects libzlang.a in zstd/build; copy if Makefile put it under c/.
            cand_a = os.path.join(zstd_c_dir, "libzlang.a")
            if os.path.isfile(cand_a) and not os.path.isfile(os.path.join(zstd_build, "libzlang.a")):
                shutil.copy2(cand_a, os.path.join(zstd_build, "libzlang.a"))

        env = os.environ.copy()
        env["ZC_LIB_DIR"] = zstd_build

        # Cold build of zc itself (timed).
        zc_ms, _ = run_cmd(
            [driver_zc, "build", proj_dir, f"-j{jobs}", f"--backend={backend}", opt],
            env=env,
        )
        c_ms = 0.0
        if backend == "c":
            c_dir = os.path.join(proj_dir, "build", "c")
            c_ms, _ = run_cmd(["make", "-C", c_dir, f"-j{jobs}"], env=env)
            bin_path = find_c_binary(proj_dir)
        else:
            bin_path = os.path.join(proj_dir, "build", "zc")

        if not bin_path or not os.path.isfile(bin_path):
            return {"backend": backend, "opt": opt, "error": "built zc binary not found"}

        bin_bytes = os.path.getsize(bin_path)
        text_bytes = text_section_size(bin_path)

        # Measure Ir (Callgrind instructions read) & runtime by running the newly built `zc`!
        run_ms, ir = measure_ir_and_run(
            bin_path, zstd_build, os.path.join(work_root, f"ir_{tag}"),
            use_callgrind, ir_backend, ir_opt,
        )
        return {
            "backend": backend,
            "opt": opt,
            "compile_ms": round(zc_ms + c_ms, 1),
            "zc_ms": round(zc_ms, 1),
            "c_ms": round(c_ms, 1),
            "ir": ir,
            "text_bytes": text_bytes,
            "bin_bytes": bin_bytes,
            "run_ms": round(run_ms, 1),
        }
    except RuntimeError as exc:
        msg = str(exc).strip().splitlines()
        tail = msg[-1] if msg else "failed"
        return {"backend": backend, "opt": opt, "error": tail}
    finally:
        shutil.rmtree(proj_dir, ignore_errors=True)
        shutil.rmtree(os.path.join(work_root, f"ir_{tag}"), ignore_errors=True)


def build_head_compiler(tmp_root, jobs):
    wt = os.path.join(tmp_root, "head_src")
    extract_head_tree(wt)
    bs = os.path.join(REPO_ROOT, "bootstrap", "zc")
    if not os.path.isfile(bs):
        run_cmd(["make", "-C", os.path.join(wt, "bootstrap"), f"-j{jobs}"], cwd=wt)
        bs = os.path.join(wt, "bootstrap", "zc")
    run_cmd([bs, "build", "zstd", f"-j{jobs}"], cwd=wt)
    run_cmd([bs, "build", ".", f"-j{jobs}"], cwd=wt)
    return os.path.join(wt, "build", "zc")


def run_suite(label, driver_zc, src_template, backends, opts, jobs, use_callgrind, ir_backend, ir_opt, work_root):
    rows = []
    for backend in backends:
        for opt in opts:
            sys.stderr.write(f"[{label}] zc {backend} {opt} ...\n")
            sys.stderr.flush()
            rows.append(bench_one(driver_zc, src_template, work_root, label, backend, opt, jobs, use_callgrind, ir_backend, ir_opt))
    return rows


def fmt_bytes(n):
    if n >= 1024 * 1024:
        return f"{n / (1024 * 1024):.2f}M"
    if n >= 1024:
        return f"{n / 1024:.1f}K"
    return f"{n}B"


def fmt_ir(n):
    if n is None:
        return "   -"
    if n >= 1_000_000_000:
        return f"{n / 1_000_000_000:.2f}G"
    if n >= 1_000_000:
        return f"{n / 1_000_000:.1f}M"
    if n >= 1_000:
        return f"{n / 1_000:.1f}K"
    return str(n)


def fmt_time(ms):
    if ms >= 1000.0:
        return f"{ms / 1000.0:.2f}s"
    return f"{ms:.0f}ms"


def fmt_delta(cur, base):
    if cur is None or base is None or base == 0:
        return "   -"
    pct = (cur - base) * 100.0 / base
    if abs(pct) < 0.05:
        return "  0.0%"
    return f"{pct:+6.1f}%"


def print_table(title, rows):
    print(f"\n=== {title} ===")
    hdr = f"{'backend':<8} {'opt':<5} {'compile':>9} {'zc':>8} {'cc':>8} {'Ir':>9} {'.text':>8} {'binary':>8} {'run':>8}"
    print(hdr)
    print("-" * len(hdr))
    for r in rows:
        if "error" in r:
            print(f"{r['backend']:<8} {r['opt']:<5} ERROR: {r['error']}")
            continue
        print(
            f"{r['backend']:<8} {r['opt']:<5} "
            f"{fmt_time(r['compile_ms']):>9} {fmt_time(r['zc_ms']):>8} {fmt_time(r['c_ms']):>8} "
            f"{fmt_ir(r['ir']):>9} {fmt_bytes(r['text_bytes']):>8} {fmt_bytes(r['bin_bytes']):>8} "
            f"{fmt_time(r['run_ms']):>8}"
        )


def print_diff_table(title, cur_rows, base_rows):
    base_map = {(r["backend"], r["opt"]): r for r in base_rows if "error" not in r}
    print(f"\n=== {title} (working tree vs baseline) ===")
    hdr = f"{'backend':<8} {'opt':<5} {'compile':>10} {'Ir':>9} {'.text':>9} {'binary':>9} {'run':>9}"
    print(hdr)
    print("-" * len(hdr))
    for r in cur_rows:
        if "error" in r:
            continue
        b = base_map.get((r["backend"], r["opt"]))
        if not b:
            continue
        print(
            f"{r['backend']:<8} {r['opt']:<5} "
            f"{fmt_delta(r['compile_ms'], b['compile_ms']):>10} "
            f"{fmt_delta(r['ir'], b['ir']):>9} "
            f"{fmt_delta(r['text_bytes'], b['text_bytes']):>9} "
            f"{fmt_delta(r['bin_bytes'], b['bin_bytes']):>9} "
            f"{fmt_delta(r['run_ms'], b['run_ms']):>9}"
        )


def main():
    ap = argparse.ArgumentParser(description="Benchmark zc by compiling zc itself and measuring Callgrind Ir.")
    ap.add_argument("--zc", default=os.path.join(REPO_ROOT, "build", "zc"), help="working-tree driver zc")
    ap.add_argument("--backends", default="native,llvm,c", help="comma list of backends")
    ap.add_argument("--opt", default="-O0,-O1,-O2,-O3,-Os", help="comma list of -O flags")
    ap.add_argument("-j", "--jobs", type=int, default=os.cpu_count() or 4, help="parallel jobs for building zc")
    ap.add_argument("--ir-backend", default="native", help="backend the built zc uses during the Ir workload")
    ap.add_argument("--ir-opt", default="-O2", help="-O flag the built zc uses during the Ir workload")
    ap.add_argument("--no-callgrind", action="store_true", help="skip Valgrind Callgrind Ir measurement")
    ap.add_argument("--no-baseline", action="store_true", help="skip building/running HEAD baseline")
    ap.add_argument("--compare", help="compare against a saved JSON file instead of HEAD")
    ap.add_argument("--save", help="save working-tree results as JSON")
    ap.add_argument("--json", action="store_true", help="output JSON instead of tables")
    args = ap.parse_args()

    backends = [b.strip() for b in args.backends.split(",") if b.strip()]
    opts = [o.strip() for o in args.opt.split(",") if o.strip()]

    if not os.path.isfile(args.zc):
        sys.stderr.write(f"error: zc not found at {args.zc}; run `build/zc build .` first\n")
        return 1

    use_callgrind = not args.no_callgrind
    if use_callgrind and shutil.which("valgrind") is None:
        sys.stderr.write("warning: valgrind not found on PATH; skipping Ir measurement\n")
        use_callgrind = False

    tmp_root = tempfile.mkdtemp(prefix="zc-bench-")
    try:
        # Static workload source tree (exact same source compiled by both working tree and HEAD).
        src_template = os.path.join(tmp_root, "zc_template")
        copy_zc_tree(src_template)

        cur_rows = run_suite(
            "work", args.zc, src_template, backends, opts, args.jobs,
            use_callgrind, args.ir_backend, args.ir_opt, tmp_root,
        )

        base_rows = None
        base_label = "HEAD"
        if args.compare:
            with open(args.compare, "r", encoding="utf-8") as fh:
                base_data = json.load(fh)
            base_rows = base_data["results"] if isinstance(base_data, dict) else base_data
            base_label = args.compare
        elif not args.no_baseline:
            sys.stderr.write("[baseline] building HEAD compiler from git archive ...\n")
            sys.stderr.flush()
            head_zc = build_head_compiler(tmp_root, args.jobs)
            base_rows = run_suite(
                "HEAD", head_zc, src_template, backends, opts, args.jobs,
                use_callgrind, args.ir_backend, args.ir_opt, tmp_root,
            )

        if args.save:
            with open(args.save, "w", encoding="utf-8") as fh:
                json.dump({"results": cur_rows}, fh, indent=2)

        if args.json:
            print(json.dumps({"current": cur_rows, "baseline": base_rows}, indent=2))
        else:
            print(f"Workload: cold build of zc itself (-j{args.jobs}); Ir workload: {ir_desc(args)}")
            print_table("working tree", cur_rows)
            if base_rows:
                print_table(f"baseline ({base_label})", base_rows)
                print_diff_table(f"delta vs {base_label}", cur_rows, base_rows)
        return 0
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)


def ir_desc(args):
    return f"cold build of zstd (-j1 --backend={args.ir_backend} {args.ir_opt})"


if __name__ == "__main__":
    sys.exit(main())
