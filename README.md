# Z (`zc`)

Z is an experimental, headerless systems programming language that compiles through LLVM (or to portable C). It brings modern software engineering features — strict module namespacing, function overloading, zero-overhead binary metadata embedding, and a safe foreign function interface — to C while staying ABI-compatible with C and standard toolchains (`gcc`/`clang`).

Full language documentation lives in [docs/](docs/README.md).

For Rust interop examples, see [Rust crates](examples/rust-crates/README.md), which uses
`pulldown-cmark`, `regex` and `base64` from crates.io through generated `rust::` modules, and
[Rustls from crates.io](examples/rustls/README.md), which binds the C API of `rustls-ffi`.

### Documentation website

The docs are published at <https://wklab.net/zc/> from `master` by CI.

The site is built from `docs/` by [docgen](https://github.com/wk1093/zregistry/tree/master/packages/docgen),
a Z program from the package registry; `docs/site.toml` holds its configuration (title,
navigation, the standard library API reference). Build it from the repository root with a
built `zc`:

```sh
git clone https://github.com/wk1093/zregistry.git build/zregistry
build/zc build build/zregistry/packages/docgen
build/zregistry/packages/docgen/build/docgen --zc build/zc --strict
python3 -m http.server -d build/docs 8000    # preview at http://127.0.0.1:8000/
```

The static site is written to `build/docs/`. `--strict` fails on broken links. CI also builds
the site and attaches it as the `github-pages` artifact.

## The Problem It Solves

Traditional C relies on text-based `#include` headers, leading to slow compilation, global namespace pollution, and brittle dependency management. Modern languages solve this with binary modules, but writing a compiler backend from scratch for every target architecture is a massive undertaking.

Z bridges this gap by acting as a smart frontend layer:

* **No headers.** Modules export their type signatures and macros directly inside compiled static libraries (`.a`).
* **Automatic namespacing.** Every function, struct, and macro is uniquely mangled to prevent global collisions.
* **Own code generator.** Writes x86-64 and AArch64 objects (ELF, COFF, Mach-O) itself by default, so cross-compiling needs only a linker. Its own optimizer inlines, hoists loop invariants and vectorizes loops with SSE2/NEON. LLVM is available for optimized builds and other targets, and C output works with any C compiler (GCC, Clang, …).

---

## Core Architecture

### Compilation Pipeline

Every build goes through one front end and one IR; only the last step differs between backends:

```
Z source ─► prepare ─► typed front end ─► ZIR ─► ZIR optimizer ─┬─► object                   (backend = native, default)
                                                                  ├─► LLVM bitcode ─► object   (backend = llvm)
                                                                  └─► C ─► C compiler ─► object (backend = c)
```

1. **Preparation.** Exported `#Xdefine` macros, imported macros and `generic` instantiation requests are resolved on the token stream, and `test` blocks are kept or stripped. Columns are preserved, so diagnostics point at the original text.
2. **Import resolution.** Imported types, functions, macros and templates are read from `.sym` files or embedded archive metadata.
3. **Typed front end.** `src/front/` parses the module into a typed AST and checks it: types, conversions, overloads, record layout, constant expressions, generics, `defer`, tuples, slices and the rest of the language. C headers named by `cdep` are read through libclang, including their macros and the bodies of the `static inline` functions a module calls (lowered by `src/zir_front.z`).
4. **ZIR.** The checked AST is lowered to ZIR, `zc`'s own small IR. ZIR is explicitly typed and ABI-neutral: integer types carry only a width, signedness lives on operations (`sdiv`/`udiv`, `sext`/`zext`, …), memory is plain loads/stores at byte offsets, records carry their exact field layout and globals are byte images plus relocations. Every module is verified before code generation.
5. **Code generation.** A backend turns ZIR into objects (see [Backends](#backends)). Imports, `.sym` files and linking are identical across backends. `zc translate <file.z>` prints the C backend's output for one file.

### Backends

| Backend | How objects are produced | Needs |
|---|---|---|
| `native` (default) | ZIR → native ZIR optimizer (`src/zir_nopt.z`) → machine code (`src/native/`), object files written directly | only a linker; x86-64 (SysV, Windows) and AArch64 (ELF, Apple). Other targets fall back to `llvm` |
| `llvm` | ZIR → LLVM bitcode (`src/llvm_bc.z`), optimized and emitted through the LLVM C API | libLLVM (already loaded with libclang) or `llc` on `PATH`; x86-64 (SysV, Windows), AArch64 (ELF, Apple) and RISC-V 64 targets |
| `c` | ZIR → self-contained C sources plus a Makefile (`src/zir_c.z`); `zc` never runs a compiler | nothing at build time; any C compiler for the target afterwards (`make -C build/c`). For uncommon architectures and systems without a normal toolchain |

All backends share the front end and ZIR, so they get the same evaluation order, integer wrap-around, conversions, layout and calling convention. The generated C makes every signed operation, alias and alignment explicit, so it does not depend on the C compiler's own choices. The compiler itself always needs libclang, which it uses to read C headers.

Select a backend in the project file (`[build] backend = c`) or per invocation with `zc build --backend=c` (also accepted by `run` and `install`).

- `--cc=<compiler>` (or `[build] cc = <compiler>`) picks the driver for C header/toolchain discovery, binding preprocessing, and linking.
- `--target=<triple>` (alias `--triple`, or `[build] triple = <triple>`) cross-compiles. `--target=all` or a comma list builds several triples, one after another, into `build/<triple>/`; see [Multiple targets](docs/build-system.md#multiple-targets-and-zc-dist). On POSIX, `zc` can pick `<triple>-gcc` from `PATH` automatically. See [Cross-compiling](docs/build-system.md#cross-compiling) for standard library lookup and driver overrides.
- `--emit-zir` keeps the ZIR dump next to each object (`build/obj/<file>.zir`). It works with `llvm` and `c`.
- `--emit-llvm` keeps the LLVM IR (`build/obj/<file>.ll`). It requires the `llvm` backend.
- `-j N` (`--jobs=N`) builds up to `N` modules at once. The default is one per CPU core.
- The `c` backend writes `build/c/`: one `.c` file per module, the C of every Z dependency under `deps/<name>/`, and a `Makefile` (compiled with `-fno-strict-aliasing -fwrapv` plus the `-O`/`-m`/`-f`/`-g` flags from `cflags`). For a cross triple the Makefile defaults `CC` to `<triple>-gcc` and `AR` to `<triple>-ar` (else `llvm-ar`/`ar`). That C is specific to the target it was generated for, because layouts are baked in: generate it with the matching `--target`. 64-bit and 32-bit (i386, ARM, wasm32, riscv32) little-endian targets are supported; big-endian triples are rejected.

Notes for both backends:

- The optimization level (LLVM's, or the native optimizer's) comes from the last `-O` flag in `cflags` (`-Os`/`-Oz` map to `-O2`). `-I`, `-D`, `-U`, `-std=`, `-m…` and `--target=` flags in `cflags` affect parsing. Without `-std=`, the configured C compiler's default dialect is used.
- Objects are always position independent, so they work in executables, static archives and shared libraries.
- Code generation errors point at the Z source in the same format as front end diagnostics. If LLVM rejects the generated IR (a `zc` bug), the IR is saved as `<object>.ll` for inspection.
- Set `ZC_LLVM_USE_LLC=1` to force the `llc` fallback instead of the in-process LLVM C API.
- The LLVM backend implements the C calling conventions of x86-64 System V, Win64, AArch64 (AAPCS64 and Apple arm64) and RISC-V LP64D: struct passing/return, HFAs, `long double`, `__int128` and varargs. `test/c-abi` checks them against the system C compiler in both directions. On other targets it reports an error suggesting `backend = c`. See [docs/abi.md](docs/abi.md).
- Not supported (reported as errors): inline assembly, `_Generic`, the `_Atomic` qualifier and `_Complex` types. Computed `goto` and the `__atomic`/`__sync` builtins work on both backends; `z::atomic` and `z::complex` replace `_Atomic` and `_Complex`. In C headers these are only an error where the macro or `static inline` function using them is actually used. Debug info (`-g`) is not emitted.
- GNU statement expressions, case ranges and variable length arrays work in Z code (and statement expressions in header macros), but not inside the bodies of `static inline` functions from C headers.
- Variable length arrays work on both backends in Z code. With the `c` backend and a non-GCC C compiler, VLA storage in a loop is released when the function returns rather than at the end of each iteration.

### Recovering a Broken Native Build

`bootstrap/` contains generated C sources for `zc` and `zstd` (generated with `backend = c`), so no existing `zc` binary is needed. The unpacked sources target x86-64 Linux. From the repository root, compile the bootstrap compiler, then build the standard library and compiler normally:

```sh
make -C bootstrap -j
./bootstrap/zc build zstd
./bootstrap/zc build .
```

On arm64 macOS, use the separate Darwin snapshot: extract `bootstrap/arm64-apple-darwin.tar.gz`
into `bootstrap/build/macos/`, run `make -C bootstrap/build/macos -j CC=clang`, and use
`./bootstrap/build/macos/zc` for the two `zc build` commands above. The generated C embeds
target-specific libc layouts and cannot be reused across these platforms.

To refresh the Darwin snapshot from a working compiler on macOS, run `zc build . --backend=c`
and archive `Makefile` and the `.c` files under `src/` and `deps/` from the resulting
`build/c/` directory. Do not include objects, binaries, or build caches.

If a change to the front end miscompiles the compiler, rebuild it from `bootstrap/` and then with the result. `test/run.sh --selfhost` checks that the result reaches a fixpoint.

Building the compiler also requires the json-c headers and library (`libjson-c-dev` on Debian-based systems).

### Diagnostics

Errors from `zc build`, `zc test` and `zc translate` are rendered in a rustc-style format: the offending source line is shown with the token underlined, the message says what was expected and what was found, and a missing `;`, `)`, `]`, `}` or `,` at a line break gets a `help:` marker where it belongs:

```
error: expected `;`, found keyword `return`
 --> src/main.z:4:18
  |
4 |     int x = a + b
  |                  ^ help: add `;` here
5 |     return x;
  |     ------ unexpected token
```

Output is colored when standard error is a terminal. Set `NO_COLOR` to disable color or `CLICOLOR_FORCE=1` to force it. Type errors use the same format. Errors from the system C compiler (only for the `c` backend, which should not produce any) and the linker keep their own formatting.

### Language Server

`zc lsp` serves JSON-RPC over standard input and output. It reports the compiler's own diagnostics (syntax, name and type errors) for unsaved `.z` buffers. Keep a `clang` matching libclang on `PATH` so C headers find its built-in headers. For project imports, build the project and its dependencies first so the server can read their symbol metadata. The server reads project include directories and `-D`, `-U` and `-std=` flags for C headers; it does not build or write project artifacts.

The [VS Code extension](vscode-zc-syntax/) starts `zc lsp --stdio` by default in trusted workspaces. The `--stdio` flag is optional when launching the server directly.

### Mangling Scheme

Symbols follow a scheme similar to Itanium C++ ABI, prefixed `_Z`:

| Encoding | Meaning |
|---|---|
| `N{len1}{n1}{len2}{n2}..._` | namespace prefix (all components inside one `N`, terminated by `_`) |
| `N_` | namespace substitution (use the last namespace component) |
| `F{len}{name}` | function name |
| `S{len}{name}` | struct name |
| `M{len}{name}` | macro name |
| `G{len}{name}` | global variable name |
| `P...E` | parameter list |
| `i f d c v l x s b g` | int, float, double, char, void, long, long long, short, bool, long double |
| `Q{T}` | pointer to T (`*`) |
| `K{T}` | const T |
| `V{T}` | volatile T |
| `U{T}` | unsigned T |
| `R{T}` | result\<T\> |
| `B{n}{T}` | fixed array `T[n]` (struct mode) |
| `A{T}` | flexible array `T[]` (struct mode) |

Example: `mylib::strings::make_view` returning `mylib::strings::StringView`, taking `const char*` and `int`:

```
_ZN5mylib7strings_F9make_viewTN_S10StringViewPQKciE
```

### Module Metadata

Each compiled module embeds a `static const char _ZZmeta_<hash>[]` string in `.rodata`:

```
NS=mylib::strings
STRUCT=_ZN5mylibN7stringsS10StringViewQKc4datai3lenE
MACRO=_ZN5mylibN7stringsM14MakeStringView (s, n) mylib::strings::make_view(s, n)
```

When a module is imported from an archive (no `.sym` available), `nm` locates the `_ZZmeta_` symbol and `strings` extracts its content. This gives importers full type and macro information without any separate header distribution.

---

## Syntax

### Namespaces

```c
ns mylib::strings;   // module lives in this namespace
cdep "stdio.h";      // emit #include <stdio.h>
import mylib::math;  // import another module
import mylib::math as math;      // import with short alias
import mylib::math as ::;        // import into global namespace (call without prefix)
```

### Functions

Functions with the same name but different parameter types are fully supported. The compiler performs type inference at call sites to select the correct overload:

```c
int square(int x)     { return x * x; }
float square(float x) { return x * x; }

int c::main() {
    int a   = square(5);     // calls int version
    float b = square(2.5f);  // calls float version
}
```

### Structs

```c
struct StringView {
    const char* data;
    int len;
};

StringView make_view(const char* s, int n) {
    StringView v;
    v.data = s;
    v.len = n;
    return v;
}
```

### Exportable Macros (`#Xdefine`)

Unlike regular `#define`, `#Xdefine` macros are exported with the module — importers can call them by qualified name:

```c
#Xdefine MakeStringView(s, n) mylib::strings::make_view(s, n)
```

Callers use:

```c
mylib::strings::StringView v = mylib::strings::MakeStringView("hello", 5);
```

### FFI (`c::`)

Raw C bindings bypass mangling entirely:

```c
void println(const char* s) {
    c::printf("%s\n", s);  // calls libc printf directly
}
```

### Project Files (`.zproj`)

```ini
[project]
name   = myapp
target = exe       ; exe | lib | dylib

[build]
src      = src
out      = build
include_dirs = include
backend  = llvm            ; llvm | c (see Backends)
cc       = clang           ; optional C compiler / linker driver
lib_dirs = ../mylib/build   ; directories containing .sym / .a files
dylib_dirs = /usr/local/lib/z ; installed library search directories
libs     = ../vendor/libtinyregex.a, /usr/lib/libsomething.so

[deps]                      ; packages, pinned in zc.lock (docs/registry.md)
shapes   = ^1.2
mylib2   = path:../mylib2
```

---

## Build

```sh
zc build <project-dir>
zc run <project-dir>   # build + execute
zc build <project-dir> --backend=c   # ZIR -> C sources + Makefile in build/c
zc build --target=all  # every supported triple, into build/<triple>/
zc dist all            # build/dist/<name>-<version>-<triple>.tar.gz per triple
zc build --debug       # debug profile (-O0 + [profile.debug])
```

Builds use the `release` profile (`-O2`) by default; `--debug` switches to the `debug` profile (`-O0`), and `[profile.release]`/`[profile.debug]` sections in `project.zproj` add per-profile `cflags`, `ldflags`, `backend` and `linkage`. Switching profiles rebuilds everything; `zc build && sudo zc install` builds once. See [docs/build-system.md](docs/build-system.md#profiles).

The build system performs incremental compilation using mtime checks: a module is only recompiled when its source, or the interface (`.sym`) of a module it imports, is newer than its object file.

`include_dirs` are used when reading `cdep` headers and passed to the C compiler by the `c` backend, so `cdep` headers outside the system include path can be used directly.

`libs` lets a project link explicit library files or linker arguments. Typical values are relative/absolute `.a` or `.so` paths, or raw flags such as `-lm`.

### Dynamic Libraries

`target = dylib` compiles with `-fPIC` and links `lib<output>.so`. Every `.sym` file it emits starts with a `LIB` declaration naming that shared object:

```
LIB libmylib.so
FUNCTION _ZN5mylib4math_F3addiPiiE
...
```

The root of a project's output directory holds only what consumers need — the executable, the static archive, or the shared object plus its `.sym` files. Everything else (`c/`, `obj/`, `_gen/`, and `sym/` for `exe`/`lib` targets) is intermediate.

Both `lib_dirs` and `dylib_dirs` are scanned for shared libraries, so pointing `lib_dirs` at another project's `build` directory is enough to link against it. For native builds, `dylib_dirs` defaults to `~/.local/lib/z`, plus `/usr/local/lib/z` and `/usr/lib/z` on Unix (override with `$ZC_DYLIB_DIR`).

`zc install [project] [--prefix=P]` installs a library into `P/lib/z` (`lib*.a` / `lib*.so`, with the `.sym` files in `sym/`) or an executable into `P/bin`. The default prefix is `$ZC_PREFIX` if set, `/usr/local` as root on Unix, or `~/.local` otherwise. See [Getting Started](./docs/getting-started.md#building-zc) for the Windows home directory and `Path` setup. `zc uninstall` removes what it wrote.

### Packages

`[deps]` declares registry, `path:` and `git:` dependencies. `zc build` resolves them into `zc.lock`, fetches and builds them in `~/.cache/z`, and adds them to `lib_dirs`. `zc add`, `zc update`, `zc fetch`, `zc package` and `zc publish` manage them; see [docs/registry.md](docs/registry.md).

A shared library is linked (`-L`, `-l`, `-Wl,-rpath`, all with absolute paths) only when the project imports one of the namespaces it provides.

---

## Feature Status

| Feature | Status |
|---|---|
| Module namespacing + mangling | ✅ |
| Static library archives (`.a`) with embedded metadata | ✅ |
| `.sym` sidecar files | ✅ |
| `import` / `import as` aliasing | ✅ |
| Global namespace import (`import x as ::`) | ✅ |
| Function overloading with type inference | ✅ |
| `result<T>` type with `ok`/`err` keywords | ✅ |
| Exportable macros (`#Xdefine`) | ✅ |
| Structs (namespaced, exported) | ✅ |
| Global variables | ✅ |
| FFI via `c::` escape | ✅ |
| Variadic functions | ✅ |
| Typed variadics with runtime type info (`...args`, `z::reflect`) | ✅ |
| Cross-compilation (`--target`; x86-64, AArch64, RISC-V 64 native C ABIs) | ✅ |
| Multi-target builds and `zc dist` archives with bundled dynamic libraries | ✅ |
| Enums (typed, namespaced, reflected) | ✅ |
| Type aliases | ✅ |
| Generics / templates (`generic<T>`, constraints, interfaces) | ✅ |
| Multiple return values (tuples) | ✅ |
| Slices, `auto`, `defer` | ✅ |
| Inline functions and const globals | ✅ |
| Struct methods | ✅ |
| Operator overloading (opt-in to define: `operators = true`) | ✅ |
| Computed `goto` (`&&label`, `goto *p`) | ✅ |
| Atomic builtins (`__atomic_*`, `__sync_*`) and `z::atomic` | ✅ |
| Complex numbers (`z::complex`) and linear algebra (`z::linalg`) | ✅ |
| `_Generic`, `_Atomic` qualifier, `_Complex`, inline assembly | ❌ |

---

See [TODO.md](TODO.md) for planned language features and tooling improvements.

## License

zc and the Z standard library are released under the MIT License.
so