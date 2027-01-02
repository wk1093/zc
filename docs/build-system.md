# Build System

`zc build` reads a `project.zproj` file, translates every `.z` file under the source directories
to C, compiles the C, and links the result.

## `project.zproj`

The file uses INI syntax. Lines starting with `;` or `#` are comments, and `;`/`#` also start an
inline comment after a value. List values are comma-separated (`csv`) except `cflags`/`ldflags`,
which are space-separated. Relative paths are resolved from the directory containing the
project file.

```ini
[project]
name = myapp            ; required; also the root namespace
target = exe            ; exe | lib | dylib
output = myapp          ; output file name
version = 0.1.0         ; needed by zc package / zc publish

[build]
src = src
out = build
include_dirs = include, vendor/include
lib_dirs = /path/to/zc/zstd/build, ../mylib/build
dylib_dirs = /usr/local/lib/z
libs = vendor/libfoo.a, -lm
cflags = -O2 -DFACTOR=3
ldflags = -lpthread
backend = llvm          ; llvm | c | native
cc = clang
triple = aarch64-linux-gnu   ; cross-compile (optional)

[deps]
json = 1.2              ; packages: see Packages and Registries
mylib = path:../mylib

[install]
deps = true             ; zc install also installs the [deps] libraries (default: false)

[hooks]
pre_build = ./scripts/gen-version.sh

[clib.zlib]             ; a C library built from source and bundled
git = https://github.com/madler/zlib#v1.3.1
```

### `[project]`

| Key | Default | Description |
|---|---|---|
| `name` | — (required) | Project name. It is also the root namespace of every module (see [Modules](./modules.md)). |
| `target` | `exe` | `exe`, `stlib` (static only), `dylib` (shared only), or `lib` (either). |
| `output` | `name` | Base name of the produced file. |
| `version` | — | `MAJOR.MINOR.PATCH`; required to [package](./registry.md#package-archives) the project. |
| `description`, `license` | — | Copied into the package manifest. |

### `[build]`

| Key | Default | Description |
|---|---|---|
| `src` | `src` | Source directories (csv), scanned recursively for `.z` and `.zgen` files. |
| `out` | `build` | Output directory. |
| `include_dirs` | — | `-I` directories (csv) for `cdep` headers. |
| `lib_dirs` | `$ZC_LIB_DIR`, else the [standard library next to `zc`](#cross-compiling) (`../lib/z`, or `../zstd/build` for an uninstalled `build/zc` in a checkout) | Directories (csv) containing Z libraries. Archives without a library interface are treated as extra linker inputs. |
| `dylib_dirs` | `$ZC_DYLIB_DIR`, else `~/.local/lib/z` on Windows and `~/.local/lib/z, /usr/local/lib/z, /usr/lib/z` on Unix, for native builds only | Directories (csv) with installed Z libraries: `.so` + `.sym` at the root, and `zc install`'s layout (`lib*.a`/`lib*.so` + `sym/*.sym`). |
| `linkage` | `dynamic` for a generic library | `static` or `dynamic`: selects the variant `zc build` produces for a generic library and, when explicitly set, prefers that linkage for its dependencies. |
| `libs` | — | Extra linker inputs (csv): paths to `.a`/`.so` files, or raw flags if they start with `-` (e.g. `-lpthread`). `-lm` is always linked, because the standard library's math modules use it. |
| `cflags` | — | Flags (space-separated). `-D` and `-U` define macros for Z sources and `cdep` headers, `-I` and `-std=` affect how headers are read, `-O` sets the optimization level (overriding the [profile](#profiles)'s), and the `c` backend passes the rest to the C compiler. |
| `ldflags` | — | Flags (space-separated) for the link step. |
| `strip` | `true` for the release [profile](#profiles), else `false` | Leave the symbol table and debug info out of linked executables and shared libraries (`-s`; `-Wl,-S -Wl,-x` on Mach-O). Shared libraries keep their exported symbols. Without an explicit setting, `-g` in the cflags turns it off. Static libraries and `zc test` builds are never stripped. |
| `backend` | `native` | Code generator: `llvm`, `c` or `native` (see [Backends](#backends)). |
| `cc` | `$CC`, then `<triple>-gcc` for a cross-build or `gcc` for a native build | C compiler/driver used for preprocessing, by the `c` backend, and for linking. `--cc` overrides this setting. |
| `triple` | host | Target triple to [cross-compile](#cross-compiling) for. |
| `targets` | per backend | The triples `--target=all` builds; see [Multiple targets](#multiple-targets-and-zc-dist). |
| `operators` | `false` | Allow this project's modules to define [operator overloads](./functions.md#operator-overloading). Code can use overloads from imported libraries without it. |
| `implicit_casts` | `false` | Allow this project's modules to define [implicit conversions](./functions.md#implicit-conversions). Code can use conversions from imported libraries without it. |

### Profiles

Every build uses one of two profiles: `release`, the default of every command, or `debug`,
selected with `--debug` (`--release` is accepted too). The profile sets the default optimization
level (`-O2` for release, `-O0` for debug) and whether outputs are [stripped](#build) (release
only). Its `[profile.debug]` or `[profile.release]` section adds settings on top of `[build]`:

```toml
[build]
cflags = -DAPP_NAME=demo

[profile.debug]
cflags = -DCHECKS      # Z code can test `#ifdef CHECKS`

[profile.release]
cflags = -O3
linkage = static
```

| Key | Description |
|---|---|
| `cflags` | Appended after `[build] cflags`, so its `-O` wins. |
| `ldflags` | Appended after `[build] ldflags`. |
| `backend` | Replaces `[build] backend`. |
| `linkage` | Replaces `[build] linkage`. |
| `strip` | Replaces `[build] strip`. |

The effective cflags are the profile's `-O` level, `[build] cflags`, then the profile's
`cflags`. A `-O` flag on the command line overrides all of them. Other section names and keys
are errors.

The build banner shows the profile (`Building project 'demo' (exe, release) ...`). The profile
is part of the build's configuration, so switching it rebuilds everything. `zc build` followed
by `sudo zc install` builds once, because both use the release profile.

### `[deps]`

Each line `NAME = SPEC` is a package dependency: a version requirement from a registry
(`1.2`, `^1.2`, `~1.2.3`, `=1.0.0`, `>=1, <2`), `path:DIR`, `git:URL#REV`, or an inline table
`{ version = "1.0", registry = "company" }`. Dependencies are resolved into `zc.lock`, built, and
added to `lib_dirs` before the project is built. See [Packages and Registries](./registry.md).

`rust:DIR` and `cargo:CRATE` add Rust crates as `rust::NAME` modules. A `[rust.NAME]` section lists
the concrete types for the crate's generic functions (`Regex::replace_all = fn(&Captures) -> String`);
see [Rust crates](./registry.md#rust-crates).

### `[install]`

| Key | Meaning |
|---|---|
| `deps` | `true` makes `zc install` also install every library in `[deps]`, including their own dependencies, into the same prefix. It installs them in build order, before the project itself, and each is a separate install that `zc uninstall NAME` removes. Registry packages are built from source instead of using a prebuilt archive. The default is `false`, where only the project is installed. |

Only the installed project's own `[install]` section is used; a dependency's is ignored.

`zc install` reuses the dependencies the last `zc build` (or `run`/`test`) prepared. The build
records them in `<out>/.zc-deps-state`: absolute paths into the cache, C libraries, and Rust
archives. While `project.zproj`, `zc.lock`, every dependency's project file and the build
settings (target, backend, profile, `--cc`, linkage) are unchanged, install uses that record
instead of resolving again. Dependencies are still recompiled if their sources changed, as a
`path:` dependency's can. A stale or missing record resolves normally.

Under `sudo`, `zc install` first runs `zc build` as the user who ran sudo (`$SUDO_USER`). It
runs through their login shell (`sudo -u USER -i`) in the current directory, with the same
project argument and build options. The build uses their `PATH`, cache, cargo toolchain and git
credentials, and the install then reuses what it prepared. Root compiles nothing and never
touches its own home directory, and no root-owned files are left in `build/`. If that build
fails, nothing is installed.

### `[linkage]`

Set linkage per dependency by library output name (without `lib` or the file extension):

```ini
[linkage]
zstd = static
greet = dynamic
```

Without an override, zc uses the library's preferred variant, normally dynamic, or the only
available variant. `[build] linkage` sets a project-wide preference. An explicit `[linkage]`
entry must be available.

Linkage flags apply to the project and every dependency, including Z packages and C libraries
from `libs`/`ldflags` (`-lfoo` or a path to `libfoo.a`/`libfoo.so`). C libraries are looked up in
`-L` directories and the C compiler's search path.

| Flag | Generic `lib` builds | Dependencies | Executable | When a variant is missing |
|---|---|---|---|---|
| (none) | both | preferred variant | dynamic | — |
| `--static` | only `.a` | archives | fully static (`-static`) when every library has an archive and the link succeeds | warns and links that library shared; the C runtime then stays shared |
| `--dynamic` | only `.so` | shared libraries | dynamic | warns and links that library statically |
| `--force-static` | only `.a` | archives only | always fully static | error |
| `--force-dynamic` | only `.so` | shared libraries only | dynamic, nothing linked statically | error |

`--static` and `--dynamic` honor an explicit `[linkage]` entry with a warning; the force variants
override it. A `dylib` target under `--static` (or an `stlib` under `--dynamic`) is built as
declared with a warning, and is an error with the force variant. With `--static`, a C library
that has no archive keeps the C runtime (`libc`, `libm`, `libpthread`, ...) shared too.

### Partial linking

Every function and global is compiled into its own unit that the linker can drop, and
executables link with the target's option for removing unreferenced code. A static link keeps
only the code a program reaches: a hello world that imports `z::io` from `libzlang.a` pulls in
`io::println` and nothing else from the standard library. Shared libraries are unaffected.

| Object format | Per-definition unit | Executable link option |
|---|---|---|
| ELF (Linux, BSD, ...) | section `.text.<name>` / `.data.<name>` | `-Wl,--gc-sections` |
| COFF (Windows) | comdat (section `.text$<name>`) | `-Wl,--gc-sections` (MinGW), `-Wl,/OPT:REF` (MSVC) |
| Mach-O (macOS, iOS) | subsections at symbols | `-Wl,-dead_strip` |
| wasm (C backend) | `-ffunction-sections -fdata-sections` | `-Wl,--gc-sections` |

The C backend passes `-ffunction-sections -fdata-sections` to the C compiler instead, except on
Mach-O, where objects are already split at symbols.

Unless `ldflags` chooses a linker (`-fuse-ld=...`), host ELF links use `mold` or, failing that,
`ld.lld` when either is on `PATH`, since GNU ld is several times slower on large links.
ELF cross-builds use the target compiler driver's default linker unless explicitly overridden.

GNU ld keeps every Windows function that has unwind data, so MinGW executables built from
LLVM- or native-generated objects (the LLVM and native backends, or the C backend with clang) link with
`-fuse-ld=lld` when `ld.lld` is on `PATH` and `ldflags` does not choose a linker. With GNU ld
(and with MinGW GCC's objects, which are not comdats), unused data and unreferenced archive
members are still dropped, but unused functions in a linked member stay.

### `[hooks]`

```ini
[hooks]
pre_build = ./scripts/gen.sh "$ZC_OUT/gen"
pre_build = echo built > "$ZC_OUT/stamp"
post_build = sha256sum "$ZC_OUT/myapp" > "$ZC_OUT/myapp.sha256"
```

Each `pre_build` line runs with `sh -c` in the project directory before anything is compiled,
and each `post_build` line after the outputs are linked, in order. A command that exits non-zero
fails the build. Hooks see these environment variables:

| Variable | Value |
|---|---|
| `ZC_PROJECT` | `[project] name` |
| `ZC_VERSION` | Effective project version (the requested version for a versioned dependency, otherwise `[project] version` or `0.0.0`) |
| `ZC_PROJECT_DIR` | absolute project directory |
| `ZC_OUT` | absolute output directory (created before `pre_build` runs) |
| `ZC_TARGET` | `exe`, `lib`, `stlib` or `dylib` |
| `ZC_TRIPLE` | target triple |
| `ZC_CC` | C compiler driver |

Hooks run on every `zc build`. `zc install` skips them when the outputs are up to date and the
hooks have not changed since the last build, so `zc build && sudo zc install` runs them once, as
your user. As in every value, ` ;` and ` #` (after a space) start a comment: chain commands
with `&&`, or write `;` with no space before it.

### `[clib.NAME]`: C libraries

A `[clib.NAME]` section declares a C library that zc fetches, builds and links with the project,
similar to CMake's `FetchContent` or Cargo's `-sys` crates:

```ini
[clib.zlib]
git = https://github.com/madler/zlib#v1.3.1     ; pinned in zc.lock
options = -DZLIB_BUILD_EXAMPLES=OFF

[clib.mini]
url = https://example.com/mini-1.0.tar.gz
sha256 = 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08

[clib.vendored]
path = vendor/vendored
build = commands
command = $CC $CFLAGS -c v.c -o "$ZC_BUILD/v.o"
command = mkdir -p "$ZC_PREFIX/lib" && ar rcs "$ZC_PREFIX/lib/libv.a" "$ZC_BUILD/v.o"
```

| Key | Meaning |
|---|---|
| `git` | Repository URL. `URL#REV` (a commit, tag or branch) also sets `rev`. |
| `rev` (`tag`, `branch`) | Revision to check out (default: the remote `HEAD`). `{version}` is replaced by the effective project version. For example, `refs/tags/{version}` selects the exact tag. |
| `url` | Source archive (`.tar.*`, `.tgz`, `.zip`; `file://` works). Needs `sha256`; when it is missing, the error prints the archive's hash. |
| `sha256` | Checksum of the `url` archive. |
| `path` | Local source directory (relative to the project). |
| `system` | `never` (default), `prefer` or `only`; see below. |
| `pkgconfig` | pkg-config module used by `system` (default: `NAME`). |
| `build` | `cmake`, `meson`, `autotools`, `make` or `commands` (default: detected from `CMakeLists.txt`, `meson.build`, `configure`/`configure.ac`, `Makefile`). |
| `subdir` | Directory of the build inside the source. |
| `options` | Extra arguments (space-separated) for the configure step, or `make` variables. |
| `command` | With `build = commands`: one shell command per line, run in the source directory. |
| `include` | Header directory inside the install prefix (default: `include`). |
| `libs` | Archives to link, by name (`foo` for `libfoo.a`; default: every `lib*.a` installed). |
| `link` | System libraries the C library needs (`-lpthread, -lm`), passed on to every consumer. |

Exactly one of `git`, `url` and `path` is required unless `system = only`. Unknown keys in
`[hooks]` and `[clib.*]` are errors.

**Building.** Before the project builds, each library is built as a static, position-independent
archive with the project's C compiler (`cc`, `$CC`, ...), `CFLAGS="-O2 -fPIC"` and, when
cross-compiling, the target triple (a CMake toolchain, a meson cross file, `--host`, or
`<triple>-ar`). The recipe installs into `<out>/clib/NAME-<key>/prefix`, where the key hashes the
source revision, the recipe and the compiler settings; a later build with the same key reuses it.
`build.log` in that directory keeps the output, and a failed build shows its last lines.
`commands` recipes get `CC`, `CFLAGS`, `ZC_SRC`, `ZC_BUILD`, `ZC_PREFIX`, `ZC_PROJDIR`,
`ZC_PROJSRC`, `ZC_PROJBUILD`, `ZC_TRIPLE`, `ZC_VERSION` and `ZC_JOBS`, and must install the archives into
`$ZC_PREFIX/lib` and the headers into `$ZC_PREFIX/include`. `ZC_SRC`/`ZC_BUILD` are the C
library's own source and build directories; `ZC_PROJDIR`/`ZC_PROJSRC`/`ZC_PROJBUILD` are the
declaring Z project's root, primary source, and output directories. A `path` source is rebuilt
in place when one of its files changes.

**Sources.** Git repositories are mirrored in `$ZC_CACHE/git` (default `~/.cache/z`) and archives
are downloaded to `$ZC_CACHE/dl`. The commit of each git library is pinned in `zc.lock` as a
`[[clib]]` entry, so a build does not fetch again and does not move when the branch does.
`zc update` (or `zc update NAME`) re-resolves the pins; `zc fetch` prepares every library ahead of
an offline build.

**Bindings.** The library's include directory is added to `include_dirs`, so `.zgen` files bind its
headers like any others (`headers = zlib.h`).

**Linking and bundling.** An executable links the archives directly. A library project
bundles them: `libNAME.a` gets the C objects as extra members and `libNAME.so` links them whole,
so the Z library is self-contained. Its `.sym` files record the include directories and `link`
flags (`CINCLUDE`/`CLINK`), which projects that import it inherit. `zc install` copies the headers
to `<prefix>/lib/z/include/<output>/NAME/` and points the installed `.sym` files there, so
installing the bindings installs the C library too. A library built from source is always
linked statically into the Z library, even under `--force-dynamic`. Two Z libraries that bundle
the same C library both link their copy, which clashes when a program uses both.

**System libraries.** `system = prefer` uses an installed copy when pkg-config finds one (its
`--cflags` and `--libs`, with `--static` under `--static`/`--force-static`), and builds the
pinned source only otherwise. `system = only` never builds and fails when the library is not
installed. Cross builds use `<triple>-pkg-config` when it exists.

**`zc add-c`.** `zc add-c NAME --git=URL[#rev]` (or `--url=URL --sha256=HASH`, `--path=DIR`,
`--system=only`) appends a `[clib.NAME]` section, builds the library, and writes
`src/NAME.zgen` binding the headers it installed (`--header=a.h,b.h` to choose them) as module
`<project>::NAME`. Any other key from the table is passed as `--KEY=VALUE` (`--build=cmake`,
`--options=-DFOO=ON`, `--system=prefer`, ...), and `--project=P` selects the project. If the
build fails, the project file is restored.

Unknown keys in other sections are ignored. Command-line `--backend=`, `--cc=` and `--triple=` override `backend`, `cc` and `triple`
(see [Getting Started](./getting-started.md#build-options)).

## Targets and outputs

| Target | Produces (in `out`) | Notes |
|---|---|---|
| `exe` | `<output>` | Links all objects, imported libraries, native linker inputs, `libs` and `ldflags`. |
| `lib` | `lib<output>.so` and `lib<output>.a`, with interfaces in `sym/` | Builds and installs both from the same objects; `--static`/`--dynamic` (and the force variants) build only one. |
| `stlib` | `lib<output>.a`, with interfaces in `sym/` | Each object embeds its module metadata, so the archive alone is enough to import from. |
| `dylib` | `lib<output>.so` and one `<namespace>.sym` per module | Each `.sym` starts with `LIB lib<output>.so`. |

Intermediate files:

```
build/
├── obj/      object files (+ .ll / .zir with --emit-llvm / --emit-zir, + .zir.c with backend = c)
├── sym/      module interfaces (exe, lib and stlib targets)
└── _gen/     bindgen output for .zgen sources
```

## Build steps

```
$ zc build .
Building project 'demo' (exe, release) ...
  front      src/main.z -> build/sym/demo.main.sym
  llvm       src/main.z -> build/obj/main.o
  link       -> build/demo
Build complete: build/demo
```

1. **bindgen:** each `.zgen` in a source directory is regenerated into `build/_gen/<name>.z`
   (see [bindgen](./c-interop.md#bindgen)).
2. **front:** each module is parsed and type checked with its imports resolved, then lowered to
   ZIR. Its `.sym` interface is written.
3. **compile:** each module's ZIR is optimized, then compiled with the selected backend (shown
   as `llvm`, `zir-c` or `native`).
4. **link / archive.**

### Incremental builds

`zc build` scans every module's `import`s and builds a dependency graph of the project's modules.
The graph is written to `build/.zc-deps`, one `module: dependency dependency ...` line per
module in build order. Modules are built in that order (dependencies first), so a module is always
checked against the current interfaces of the modules it imports.

A module is rebuilt (checked and compiled again) when:

- its source is newer than its object file, an output is missing, or a C header it
  read (including a transitive `#include`) changed or disappeared, or
- a declaration it **uses** from a module it imports, directly or transitively, changed after
  it was last built.

The interface is the module's `.sym` file. After a module is rebuilt, its `.sym` is rewritten only
when its contents changed, so editing a function body rebuilds only that module. When an imported
`.sym` did change, the importer is not rebuilt right away: `zc` computes a fingerprint of the part
of its imports' interfaces that the module can reach. It starts from the names in the module's
source, adds every declaration (function, struct, typedef, global, macro, enum, generic body)
that defines one of them, then the names those declarations mention, until nothing new is
found. Operator and iterator functions (`__op_*`, `iter`, `next`, ...) are always included. The
fingerprint is stored next to the object file as `<module>.o.ifc`, and the module is rebuilt
only when it differs. So adding an export to a module rebuilds just that module, while changing
a signature, struct, `inline` function or exported constant also rebuilds the modules that
reach it, including through another module's types. Standard and external libraries are covered
by the build stamp below. An unchanged object file is kept, and the link step runs on every build.

If modules import each other, the build stops with
`error: modules import each other in a cycle: app::a, app::b`. When a module fails to compile,
the modules that depend on it are skipped and reported. Unrelated modules are still built, so
fixing the error doesn't force a full rebuild.

### Parallel builds

Modules are built in parallel by default, one worker process per CPU core. A module starts as
soon as every module it imports has its `.sym` file. Each worker checks, lowers and compiles one
module. Its output is printed in build order, so errors appear in the same order as in a serial
build. `-j N` (or `--jobs=N`) caps the number of workers, and `-j1` builds everything in the
`zc` process itself. The link step always runs last, after every module.

On Linux and macOS workers are forked. On Windows, which has no `fork`, `zc` starts copies of
itself instead. Each one gets a job file in `build/.zc-jobs/` describing its module, and the
files are deleted once the worker finishes. Windows waits on at most 64 workers at once, so
there `-j` is capped at 64. Setting `ZC_BUILD_WORKERS=exec` uses the Windows scheme on POSIX
too, which is how it is tested.

A build starts no helper processes apart from the C compiler and the linker. Directories,
source discovery and path lookups use the standard library, and `#define`/`#if`/`#ifdef`/`#line`
in Z modules are handled by a built-in preprocessor. It loads the C compiler's predefined macros
once (`cc -dM -E`) before the workers fork. A module that needs more, such as function-like
macros in code, `##`, `#include` or line splices, is preprocessed by `cc -E` as before. Both paths
produce identical objects. `ZC_EXTERNAL_PP=1` always uses `cc -E`.

Changing the profile, backend, triple, C compiler, `cflags`, include directories, `--emit-llvm`/`--emit-zir`,
the compiler binary or an external library rebuilds everything. The build records the paths
and individual modification times of the `zc` binary and of the `.a`, `.so`, `.dylib` and `.sym`
files in `lib_dirs` and `dylib_dirs`. It uses nanosecond precision where the platform provides it.

### Caches and timing

`build/cache/scan` remembers each module's namespace and imports, keyed by a hash of its source,
so a no-op build does not re-scan unchanged files. `build/cache/cheader/` keeps parsed C headers (the clang AST of each `cdep` set) and text derived
from them, such as the typedef names of hoisted `#include`s. Each entry records the headers it read
and is used only while none of them changed, so the folder can be deleted at any time.

`ZC_TIME=1 zc build` prints, after each module, how long each phase took in microseconds: `front`
(parse, check and lower), `irgen` (ZIR to LLVM IR), and LLVM's `parse`, `verify`, `opt` and
`emit`. On a cold build of `zc` itself the front end and IR generation take about 10% of the time
and LLVM the rest.

## Backends

| Backend | Pipeline |
|---|---|
| `native` (default) | Z → typed front end → ZIR → object file, written by `zc` itself (no LLVM) |
| `llvm` | Z → typed front end → ZIR → LLVM bitcode → object ([supported targets](./abi.md#targets)) |
| `c` | Z → typed front end → ZIR → self-contained C sources and a Makefile in `build/c/` (no compiler is run) |

Without `[build] backend` or `--backend`, `native` is used for the targets it supports and `llvm`
for the rest (RISC-V and anything else without a native code generator). Use `--backend=llvm`
for release builds that need LLVM's optimizer, debug info or unwind tables.

All backends share the front end and ZIR, so a program behaves the same on each. Before any
backend runs, the ZIR optimizer folds constants, forwards values through local variables, removes
dead code and simplifies the control flow, and marks the locals a backend may keep in registers.

- `llvm` has the most thorough optimizer. It needs libLLVM or `llc`; ZIR is handed to LLVM as bitcode.
- `c` only writes C: `build/c/` gets one `.c` file per module, the C of every Z dependency
  (including the standard library) under `deps/<name>/`, and a `Makefile` that builds the
  project's output. `zc` never invokes a C compiler in this mode, so it is meant for systems
  without a normal toolchain or uncommon architectures: copy `build/c` over and run `make`.
  The Makefile honors `CC`, `AR`, `CFLAGS` and `OUTDIR`; for a cross triple, `CC`/`AR` default to
  `<triple>-gcc`/`<triple>-ar`. Header discovery still uses libclang and needs the target's C
  headers (from `--cc`/`<triple>-gcc`, or `cflags`). `zc install` is not available for `c`.
- `native` is the default. Its code runs about as fast as `llvm`'s on typical loops and calls,
  it compiles several times faster (building `zc` itself on one thread takes about a quarter
  of the time), and it needs nothing but a linker, so
  cross-compiling to any of its targets works out of the box. It supports x86-64 (System V and
  Windows) and AArch64 (Linux/ELF and Apple), writing ELF, COFF or Mach-O objects. It does not
  emit debug or unwind information yet (Win64 unwind tables excepted).

Because `native` has no external optimizer behind it, it runs a second ZIR optimizer
(`src/zir_nopt.z`) after the shared one, controlled by the `-O` level (from the [profile](#profiles), `cflags` or the command line):

| Level | Native optimization |
|---|---|
| `-O0` | Shared ZIR cleanup and register allocation only. |
| `-O1` | Inlining of small functions, tail-recursion elimination, scalar replacement of local records, division by constants as multiply-and-shift, if-conversion of small branches into conditional moves (`cmov`/`csel`), loop rotation, loop-invariant code motion and common subexpression elimination. Locals stored once and only read afterwards are forwarded to their readers; shift/or pairs become rotates (`ror`/`extr`). Loop counters narrower than 64 bits that provably never wrap (stepped by a constant or by an enclosing loop's counter) get a 64-bit twin, which removes sign extensions from indexing; array indexes of the form `invariant + i` that provably never overflow are split so the invariant part becomes a base pointer computed once before the loop; values proved non-negative (clamps, `min`/`max` with constants) are zero- rather than sign-extended; constant arms of conditional moves inside loops are kept in registers. Block layout uses static branch hints: paths that end in `unreachable` or return a constant are moved out of line, and loop latches that the header branches to directly are placed above the header. |
| `-O2`, `-O3`, `-Os` | `-O1`, plus integer narrowing (undoing C promotion where the result is truncated), loop vectorization (simple counted loops over arrays, including rows of a 2-D array indexed `row * n + j`: element-wise arithmetic, conversions, splatted constants and integer sum reductions run 16 bytes at a time with SSE2 on x86-64 and NEON on AArch64, unrolled up to 4 times with separate reduction accumulators, with runtime overlap checks and a scalar tail) and, on x86-64, live-range splitting so values spilled across a function are kept in registers inside loops. |

`--emit-zir` writes the ZIR after both optimizers.

At every level, loads from `const` globals at constant offsets are replaced by their values
(`const` globals are placed in read-only data), and the code generators fold memory operands,
sign/zero extensions and scaled indexes into loads and addressing modes on both architectures. From
`-O1`, redundant loads are reused (load CSE), small constant `memcpy`/`memset` calls become
inline moves, compares of extended values are done in the narrow type, and calls with constant
arguments are favoured for inlining. On x86-64, branches are relaxed to their short form when the
target is near, and `rcx`/`rdx` are handed to the register allocator for values that live only
across instructions that do not need them as scratch.

Every backend needs libclang to read C headers. See
[Getting Started](./getting-started.md#requirements) for setup.
`--emit-llvm` keeps `build/obj/*.ll`. `--emit-zir` keeps `build/obj/*.zir`.

## Cross-compiling

Set `triple` (or pass `--target=<triple>`; `--triple` is an alias). Use a full target triple such as
`aarch64-linux-gnu`, not just the architecture. On POSIX, `zc` automatically uses
`<triple>-gcc` from `PATH` for cross-builds unless `--cc`, `[build] cc`, or `$CC`
selects another driver:

```sh
zc build . --triple=aarch64-linux-gnu
zc build . --triple=x86_64-w64-mingw32 --cc=x86_64-w64-mingw32-gcc
zc build . --triple=riscv64-linux-gnu --cc=clang      # clang gets --target=<triple> automatically
```

For a compiler installed at `<prefix>/bin/zc`, the default lookup checks
`<prefix>/lib/z/<triple>/` for `libzlang.a` or `libzlang.so`, using the exact triple spelling.
Native builds can also use `<prefix>/lib/z/`; cross-builds do not fall back to host libraries.
`[build] lib_dirs` or `ZC_LIB_DIR` overrides this lookup. If a module imports `z` or `z::...`
and no archive is found for the requested target, `zc` prints a warning with the expected layout.
To populate the directory, build a separate copy of the `zstd` project for the target,
then use `zc install <zstd-project> <prefix>/lib/z/<triple>` with the same target options.
For toolchains without shared-library support, use a `stlib` target to build and install just the archive.

- LLVM and the native backend generate the Z object files internally. The C driver still tells `zc` where to find
  target headers, preprocesses C bindings, and links executables and shared libraries with
  the target startup objects and runtime libraries.
- libclang parses `cdep` headers for the target triple. With a gcc-style cross driver, `zc`
  asks the driver for its system include directories, so the target's headers are used
  rather than the host's.
- With `backend = "llvm"`, the triple must be one of the [supported targets](./abi.md#targets);
  `backend = "native"` supports the x86-64 and AArch64 ones. For anything else, use
  `backend = "c"`, which only needs a C compiler for the target.
- Libraries you link (including `libzlang.a`) must be built for the same triple.
- ZIR supports little-endian targets with 64-bit pointers and, with the llvm and `c` backends,
  32-bit ones (i386, 32-bit ARM, wasm32, riscv32). Big-endian triples are rejected.
- A single cross `--target` without `--out-dir` builds into `build/<triple>/`, like `--target=all`,
  so it never mixes objects with (or replaces) the host build.
- Without `cc`, `$CC` or `--cc`, a cross build uses `<triple>-gcc` (for `armv7-*` also
  `arm-*-gcc`), else `clang --target=<triple>` if it can compile and link a C program against the
  target's own C library (glibc for `*-linux-gnu*`, never the host's glibc otherwise). For the `c`
  backend only the target's headers are needed.
- Bindings for C headers (`.zgen` modules such as `z::cstdio`) are generated with the target's
  preprocessor (`cc`, plus `--target=<triple>` for clang), so they describe the target's C library.
- Windows (`x86_64-w64-mingw32`) is supported by the standard library. Its POSIX-only parts use
  Windows equivalents: `fs::stat` treats `lstat` as `stat` and reports `mtime_nsec = 0`,
  `fs::temp_dir` uses `%TEMP%`, and `io::popen` uses `_popen`. `z::os`, `z::env`, `z::process` and
  `z::dl` use the Win32 API (`CreateProcess`, `LoadLibrary`, ...). A cross-built `.exe` can be
  tested with `wine`.

## Multiple targets and `zc dist`

`--target` also accepts `all` or a comma-separated list (`--target=x86_64-linux-gnu,aarch64-linux-gnu`)
for `build`, `install`, `uninstall` and `dist`. Each triple is built by its own `zc` process into
`build/<triple>/` (or `<out-dir>/<triple>`). A triple that fails does not stop the others: it is
reported in the summary as skipped (no usable C toolchain, toolchain cannot link, or no standard
library for it) or failed, and the command succeeds if at least one triple succeeded.

`all` depends on the backend:

| Backend | Triples |
|---|---|
| `native` | `x86_64-linux-gnu`, `aarch64-linux-gnu`, `x86_64-linux-musl`, `aarch64-linux-musl`, `x86_64-w64-mingw32`, `x86_64-apple-darwin`, `aarch64-apple-darwin` |
| `llvm` | the `native` list plus `riscv64-linux-gnu`, `x86_64-unknown-freebsd`, `aarch64-unknown-freebsd`, `i686-linux-gnu`, `armv7-linux-gnueabihf`, `wasm32-wasi` |
| `c` | the `llvm` list plus `powerpc64le-linux-gnu`, `mips64el-linux-gnuabi64`, `loongarch64-linux-gnu` |

`[build] targets` replaces the list for a project (space- or comma-separated):

```ini
[build]
targets = x86_64-linux-gnu, i686-linux-gnu, aarch64-linux-gnu
```

With `ZC_LIB_DIR`, a multi-target build only uses `$ZC_LIB_DIR/<triple>/` for a non-host triple,
so the host's standard library never stands in for another target's.

```sh
zc build --target=all zstd               # build/<triple>/ for every usable triple
sudo zc install --target=all zstd        # host -> <prefix>/lib/z, others -> <prefix>/lib/z/<triple>
zc uninstall --target=all zlang
```

Installing for a non-host triple puts libraries in `<prefix>/lib/z/<triple>/` and executables in
`<prefix>/lib/z/<triple>/bin/`, which is where cross builds look for that triple's standard
library. Installs reuse an up-to-date build, so `zc build --target=all` followed by
`sudo zc install --target=all` compiles nothing twice.

`zc dist [<triple>|all]` (default: the host) builds the project (release profile) and writes
`build/dist/<output>-<version>-<triple>.tar.gz`. The archive contains the installed layout
(`bin/`, `lib/z/`) plus every dynamic library the outputs need that is not a system library:
`zc` reads the ELF `DT_NEEDED`, PE import and Mach-O load commands and bundles the ones found in
the project's output, `lib_dirs`, `-L` paths and rpaths (DLLs next to the `.exe` on Windows).
Libraries from the system directories (libc, libm, `KERNEL32.dll`, `/usr/lib`, ...) are left out.
For the `c` backend the archive holds the generated C package instead. `--dist-dir=<dir>`
changes the output directory.

## Libraries

### Generic (`target = lib`) and static-only (`target = stlib`)

```ini
; mylib/project.zproj
[project]
name = mylib
target = lib

[build]
src = src
out = build
```

Consumers add `lib_dirs = ../mylib/build` and `import mylib::strings;`. This project builds a
shared library by default. Set `[build] linkage = static` to build its archive instead, or use
`target = stlib` to build and install only the archive. A generic library always builds both
variants from the same objects (the second is only an archive or link step), and `zc install`
installs both with one set of module interfaces.

### Shared (`target = dylib`)

```c
// greet/src/main.z   (project.zproj: name = greet, target = dylib, output = greet)
ns ::;
cdep "stdio.h";
void hello(const char *who) { c::printf("hello, %s\n", who); }
```

```c
// app/src/main.z     (project.zproj: dylib_dirs = /opt/zlibs)
import greet;
int c::main() {
    greet::hello("world");
    return 0;
}
```

```sh
zc build greet                 # greet/build/libgreet.so + greet/build/greet.sym
zc install greet /opt/zlibs    # builds, installs the .so and .sym files, and lists installed paths
zc install greet               # or into ~/.local/lib/z (+ sym/), /usr/local/lib/z under sudo; --prefix=P for P/lib/z
```

The consumer sets `dylib_dirs = /opt/zlibs` (or relies on the default, which searches
`~/.local/lib/z`, `/usr/local/lib/z` and `/usr/lib/z`) and imports
the namespace. The `.so` is linked only if one of its namespaces is imported, and the executable
gets an `rpath` to its directory.

`zc install` rebuilds only what changed in sources, project settings or dependency libraries
since the last build. It does not treat a different `zc` binary as a change, so a plain
`zc build` followed by an install compiles nothing twice, even when the two commands find
different copies of `zc`. Under `sudo`, the user's build also does the compiling itself. Files that are already installed and
unchanged are not rewritten, and changed ones are replaced rather than rewritten in place, so
running programs that use them keep working. A plain `zc build` still rebuilds everything when
the compiler changes.

### API docs

For static and shared libraries, `zc install` also writes documented API declarations from the
available source and generated modules to `<lib-dir>/doc/<output>/<module>.z`. These files contain
hover documentation, not function bodies, and are not used to compile or link programs. For
example, `zc install zstd --prefix=/opt/z` puts standard library docs under
`/opt/z/lib/z/doc/zlang/`. `zc uninstall` removes them along with the installed library.

`[deps]` packages are built with `--emit-docs`, which writes the same kind of files to the
dependency's build output as `<out>/doc/<output>/<module>.z`. Unlike installed docs, these also
list undocumented declarations, so the language server can show hover and go-to-definition for
registry and git packages whose project files aren't kept. Pass `--emit-docs` to `zc build` to
write them for your own library, or run `zc doc [project] [--dir=DIR]` to write them from the
sources without building (to `DIR`, default `<out>/doc/<output>/`).

An API doc file is valid Z source that lists each exported declaration, preceded by its doc
comment converted to Markdown `//` lines:

- function and method signatures (`static` methods, `operator` overloads and `c::` functions included)
- structs, unions, enums and interfaces with their bodies
- typedefs and `prop` declarations
- globals, with the initializer kept only for single-line `const` values
- `#Xdefine` macros, including continuation lines
- `export import` re-exports

Declarations inside `generic<...>` blocks are written inside the same blocks. A
`// ---- Name ----` comment in the source is copied as a section heading before the next
declaration. `static` functions, `#define` macros, function bodies, `test` blocks and `cextern`
blocks are left out. The [`apidoc`](https://github.com/wk1093/zregistry/tree/master/packages/apidoc)
registry package parses these files.

Library targets are compiled as position-independent code with every backend, so a
`dylib` can link static libraries such as `libzlang.a`.

## Installing `zc` itself

See [Getting Started](./getting-started.md#building-zc).
