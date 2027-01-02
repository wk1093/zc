# Getting Started

## Requirements

`zc` is self-hosted: it is written in Z and is built by an existing `zc` binary. You need:

- Linux. The default `native` backend targets x86-64 and AArch64; the `llvm` backend (used automatically for other targets) adds RISC-V 64 (see [ABI](./abi.md#targets)), and other systems can use `backend = c`.
- `libclang` and a matching `clang` on `PATH` for its built-in headers
- a GNU-compatible C compiler (`gcc` by default) — used for preprocessing and linking
- the json-c headers and library (`libjson-c-dev` on Debian-based systems) to build the compiler itself

## Building `zc`

From the repository root, compile the pregenerated C sources in `bootstrap/` (which include `zstd`), then build the standard library and the compiler:

```sh
make -C bootstrap -j                    # builds bootstrap/zc with just a C compiler
./bootstrap/zc build zstd               # builds zstd/build/libzlang.{a,so}
./bootstrap/zc build .                  # builds build/zc
```

`bootstrap/` is also the recovery path when `build/zc` is broken. Once you have a working
`build/zc`, rebuild with it the same way (`build/zc build zstd && build/zc build .`). Put `build/zc`
on your `PATH` (the rest of these docs call it `zc`).

To install a working toolchain from the checkout, install both projects under the same prefix.
Each install builds its project first; the standard library is installed in both variants:

```sh
sudo ./build/zc install zstd
sudo ./build/zc install .
```

Under `sudo` (or as root) this puts the compiler in `/usr/local/bin` and the standard library in
`/usr/local/lib/z`. Without `sudo`, the default prefix is `~/.local` instead (`~/.local/bin` and
`~/.local/lib/z`). Make sure the `bin` directory is on your `PATH`; `zc install` prints a note when
it isn't. Projects without explicit `lib_dirs` use the standard library next to the installed
compiler. `install .` alone installs only the compiler.

When running `zc` on Windows, `zc install` uses `%HOME%\.local` if `HOME` is nonempty, otherwise
`%USERPROFILE%\.local` (or `HOMEDRIVE` + `HOMEPATH` if `USERPROFILE` is unset). Add that
prefix's `bin` directory to your **user Path** once to run installed commands. Libraries go
under the same prefix's `lib/z`. Use `--prefix` or `ZC_PREFIX` to choose a different prefix.

### Prebuilt nightly

The `nightly` workflow publishes an x86_64 Linux build of the latest commit as the
[`nightly` prerelease](https://github.com/wk1093/zc/releases/tag/nightly). It is built on Ubuntu
24.04 and needs that release's libclang 18. For example, in a GitHub Actions job on
`ubuntu-24.04`:

```sh
sudo apt-get install -y gcc libclang1-18 libclang-common-18-dev libjson-c5
curl -fsSL https://github.com/wk1093/zc/releases/download/nightly/zc-nightly-x86_64-linux-gnu.tar.gz | tar -xz
export PATH="$PWD/zc-nightly-x86_64-linux-gnu/bin:$PATH"
```

The archive has `bin/zc`, the standard library in `lib/z` (found next to the compiler) and
these docs in `share/doc/z`. `libclang-common-18-dev` provides clang's built-in headers such as
`stddef.h`.

## Your first project

A project is a directory with a `project.zproj` file and a source directory:

```
hello/
├── project.zproj
└── src/
    └── main.z
```

`project.zproj`:

```ini
[project]
name = hello
target = exe
output = hello

[build]
src = src
out = build
lib_dirs = /path/to/zc/zstd/build   ; the standard library
```

`src/main.z`:

```c
import z::io;

int c::main(int argc, char **argv) {
    io::println("Hello, world!");
    for (int i = 1; i < argc; i++) {
        const char *arg = argv[i];
        io::println("{}", arg);
    }
    return 0;
}
```

The entry point is the C symbol `main`, so it is written `c::main` (the `c::` prefix turns off
[name mangling](./c-interop.md)). Build and run:

```sh
zc build hello      # -> hello/build/hello
zc run hello        # build, then execute build/hello
zc run hello -- "two words" --literal   # pass two arguments to hello
```

`zc build` with no argument builds the project in the current directory. See
[Build System](./build-system.md) for every project key.

## CLI reference

```
zc [-C dir] <command> [args]
```

`-C dir` runs the command in `dir`, so relative paths in its arguments start there.

| Command | Description |
|---|---|
| `build [project.zproj\|dir]` | Build a project (default: `.`). |
| `run [project.zproj\|dir] [-- args...]` | Build, then run the executable. Put compiler flags before `--`; everything after it is passed to the executable. For `lib`/`dylib` targets it only builds (with a warning) and rejects executable arguments. Reports `executable exited with a non-zero status.` and exits 1 if the program fails. |
| `test [project] [--no-run] [filter...]` | Build the project's `test` blocks and run them ([Testing](./testing.md)). Exits 1 if a test fails. |
| `install [project] [--prefix=P] [--destdir=D] [dir]` | Resolves declared `[deps]`, builds the project, installs it, and prints every installed path. Libraries go into `D P/lib/z` with their interfaces and API docs; a generic `lib` installs both variants. Executables go into `D P/bin`. Dependencies are prepared in the package cache, not installed into the prefix. `P` defaults to `$ZC_PREFIX`, else `/usr/local` as root on Unix (including `sudo`), else `~/.local`. With `dir`, everything goes into that one directory. The installed files are recorded in `lib/z/.installed/<output>.files`. Under `sudo`, it first runs `zc build` as `$SUDO_USER` and installs what that build produced ([details](./build-system.md#install)). `install z:NAME[@REQ]` installs a registry package instead of a local project ([details](./registry.md#installing-packages)). |
| `uninstall [project\|name] [--prefix=P] [--destdir=D] [dir]` | Remove the files a previous `install` wrote. |
| `add NAME[@REQ] [--path=DIR\|--git=URL[#rev]] [--registry=R] [--project=P]` | Add a [package dependency](./registry.md) to `[deps]` and update `zc.lock`. |
| `update [NAME...] [--project=P]` | Re-resolve dependencies ignoring `zc.lock` (all of them, or just NAMEs). |
| `fetch [project]` | Download and build every dependency. `fetch z:NAME[@REQ]` downloads a registry package and prints its directory. |
| `package [project]` | Build `<out>/pkg/NAME-VERSION.zpkg` from a `lib`/`dylib` project. |
| `publish [project] [--registry=R]` | Package the project and add it to a local registry. |
| `doc [project] [--dir=DIR]` | Write a library's [API docs](./build-system.md#api-docs) (the `--emit-docs` files) to `DIR` without building it (default: `<out>/doc/<output>/`). |
| `translate <file.z>` | Translate one Z file to C on standard output. |
| `lsp [--stdio]` | Start the [language server](./tooling.md) on standard I/O. |
| `bindgen <config.zgen> [--stdout]` | Generate Z bindings from C headers ([C Interop](./c-interop.md#bindgen)). |
| `demangle <symbol>...` | Decode `_Z` symbols, e.g. `zc demangle _ZN4demo4geom_F4areaPE` prints `_ZN4demo4geom_F4areaPE => demo::geom::area`. |
| `mangle <ns::name>...` | Encode a qualified name as a function symbol with no parameters. |

A project argument may be a `.zproj` file, a directory containing `project.zproj`, or a path
`p` for which `p.zproj` exists.

### Build options

These options are accepted by `build`, `run`, `test`, `install`, `fetch`, `package`, and `publish`.

| Option | Effect |
|---|---|
| `--backend=llvm\|c\|native` | Code generator. Default: `[build] backend`, else `native` (`llvm` for targets native lacks; see [Backends](./build-system.md#backends)). |
| `--static` | Build only static library variants, link static Z and C dependencies, and produce a fully static executable when possible; falls back to shared libraries with a warning. |
| `--dynamic` | Build only shared library variants and link shared dependencies; falls back to archives with a warning. |
| `--force-static` | Like `--static`, but every library must be static and the executable is always fully static; fails otherwise. |
| `--force-dynamic` | Link nothing statically; fails when a library has no shared variant. |
| `--cc=<compiler>` | C compiler / linker driver. Precedence: `--cc`, `[build] cc`, `$CC`, then `gcc` for native builds or `<triple>-gcc` on POSIX for cross-builds. |
| `--emit-llvm` | Use the `llvm` backend and keep `build/obj/<file>.ll`. Conflicts with other `--backend` values. |
| `--triple=<target>` | Cross-compile for a target triple (see [Build System](./build-system.md#cross-compiling)). |
| `--emit-zir` | Keep `build/obj/<file>.zir`. |
| `--emit-docs` | For libraries, write [API docs](./build-system.md#api-docs) to `build/doc/<output>/` for the language server. Always on for `[deps]` builds. |
| `-j N`, `-jN`, `--jobs=N` | Build up to `N` modules at once. Default: one per CPU core; `-j1` builds in a single process. |

Options may appear before or after the project argument; unknown `--` options are errors.

### `zc translate`

`translate` prints the C that the `c` backend generates for one file (Z → ZIR → C). If the file belongs to a project (a
`project.zproj` is found above it), the file gets the same namespace, include directories and import
search paths as in `zc build`; build the project first so imported modules' metadata exists.
Outside a project it uses the file's `ns` declaration and looks for metadata in the file's
directory, `.`, `build/sym`, `build` and the default `dylib_dirs`. The output is specific to the host target
(or `[build] triple`), because record layouts are already resolved. A build with `backend = c`
keeps the same C in `build/obj/<file>.zir.c`.

### Environment variables

| Variable | Effect |
|---|---|
| `CC` | C compiler override when neither `--cc` nor `[build] cc` is set. |
| `ZC_DYLIB_DIR` | Default for `dylib_dirs` (`~/.local/lib/z` on Windows; also `/usr/local/lib/z` and `/usr/lib/z` on Unix), and `zc install`'s library directory when no `--prefix` is given. |
| `ZC_PREFIX` | Default `zc install` prefix (`/usr/local` as root on Unix, else `~/.local`). |
| `ZC_LIB_DIR` | Default `lib_dirs` (default: the standard library next to `zc`, or the checkout's `zstd/build` when running `build/zc` from the source tree). |
| `ZC_REGISTRY` | URL or directory of the `default` package registry (built in: https://github.com/wk1093/zregistry.git). |
| `ZC_CONFIG` | Directory holding the `registries` file (default `~/.config/z`). |
| `ZC_CACHE` | Package cache (default `~/.cache/z`). |
| `ZC_BUILD_FROM_SOURCE=1` | Build registry packages from source even when a prebuilt target exists. |
| `ZC_LLVM_USE_LLC=1` | Use `llc` instead of the in-process LLVM C API. |
| `NO_COLOR`, `CLICOLOR_FORCE=1` | Disable / force colored [diagnostics](./diagnostics.md). |

## Next steps

- [Syntax](./syntax.md) — what is the same as C and what is new
- [Modules](./modules.md) — `ns`, `import`, and how files map to namespaces
- [Standard Library](./stdlib.md)
