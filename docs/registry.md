# Packages and Registries

A project declares its dependencies in a `[deps]` section. `zc build` (and `run`, `test`,
`install`) resolves them, fetches and builds each one, pins the result in `zc.lock`, and adds
every package's directory to the project's `lib_dirs`. A package is an ordinary `lib` or `dylib`
project, so nothing new is needed in the module loader: the package's `.sym` files and archive are
found exactly like a hand-written `lib_dirs` entry.

## Declaring dependencies

```ini
[project]
name = app
target = exe
version = 0.1.0

[deps]
json  = 1.2                      ; ^1.2: >= 1.2.0, < 2.0.0
http  = =0.4.1                   ; exactly 0.4.1
log   = ~0.3                     ; >= 0.3.0, < 0.4.0
math  = >=1.0, <1.5              ; every comma-separated constraint must hold
mylib = path:../mylib            ; a local project, built from source
mathffi = rust:../math-ffi       ; a local Cargo crate exporting a C ABI
imageffi = cargo:image-ffi       ; a crate fetched from crates.io
fancy = git:https://example.com/fancy.git#v2.0.0
corp  = { version = "1.0", registry = "company" }
```

| Form | Meaning |
|---|---|
| `1.2`, `^1.2` | compatible: `>= 1.2.0, < 2.0.0`; for `0.x` the minor is the breaking part (`^0.3` is `< 0.4.0`) |
| `~1.2.3`, `~1.2` | patch updates: `< 1.3.0` (`~1` is `< 2.0.0`) |
| `=1.2.3`, `=1.2` | exact (or exact prefix: `=1.2` is any `1.2.x`) |
| `>=`, `>`, `<=`, `<` | bounds; combine with commas |
| `*` or empty | any version |
| `path:DIR` | a local project (relative to the declaring project); `{ path = "DIR" }` also works |
| `rust:DIR` | a local Rust crate (relative to the declaring project); see below |
| `cargo:PACKAGE` | a Rust crate from crates.io; see below |
| `git:URL#REV` | a git repository at a tag, branch or commit; `{ git = "URL", rev = "v1" }` also works |
| `{ version = "...", registry = "R" }` | a package from a named registry |

Each package's root namespace is its project name: a package named `json` provides `json::...`
modules (one per source file, as for any project), so package names and imports never clash.

### Rust crates

With `cargo` on `PATH`, declare a local crate as `geo = rust:../geo` in `[deps]`, or use
`md = cargo:pulldown-cmark` to let Cargo resolve and download a crate from crates.io. Cargo uses
its normal configuration, including crates.io source replacements. Z records the selected crate
version in `zc.lock`; run `zc update md` to resolve it again. Every Rust dependency lives under
the `rust::` namespace, much as raw C declarations live under `c::`: the dependency key names the
Z module (`rust::md`), must be a Z identifier, and need not match the Cargo package name.

Z handles two kinds of crates:

- **Ordinary Rust libraries** (anything without `crate-type = ["staticlib"]`) get a generated
  native bridge. Z reads the crate's public API from rustdoc's JSON output (enabled on stable Rust
  with `RUSTC_BOOTSTRAP=1`), writes a small Rust crate of `extern "C"` functions whose argument
  and return layouts match Z types exactly, and generates one Z module per public Rust module:
  `pulldown_cmark::html::push_html` becomes `rust::md::html::push_html`. Import the root module and
  each submodule you use (`import rust::md; import rust::md::html;`).
- **C-ABI crates** (`crate-type = ["staticlib"]`, such as `rustls-ffi`) are bound through their C
  header like any C library. Z uses the header the crate ships (found through the build script's
  `cargo:include=DIR` metadata or cargo-c's `[package.metadata.capi.install.include]`), and runs
  cbindgen (respecting the crate's `cbindgen.toml`) only when there is none.

The native bridge maps Rust types to Z types:

| Rust | Z |
|---|---|
| integers, floats, `bool` | the same-sized Z type; `char` is a `uint32_t` code point |
| `&str`, `&String`, `&Path`, `Cow<str>` arguments | `str` |
| `String`, `Cow<str>`, `Box<str>` results | an owned `string::String` (borrowed results are `str` views) |
| `&mut String`, `&mut Vec<T>` | `string::String *`, `vec::Vec<T> *` (updated in place) |
| `&[T]`, `&mut [T]`, `Vec<T>` | `const T[:]`, `T[:]`, `vec::Vec<T>` |
| `[P; N]` of a primitive `P` (also nested, e.g. `[[f32; 3]; 2]`) | results: `&[P; N]` is a `const P[:]` view, `[P; N]` a `vec::Vec<P>`; non-nested `[P; N]` and `&[P; N]` arguments take a `const P[:]` (zero-padded or truncated to `N`) |
| `&[[P; N]]`, `Vec<[P; N]>` | flattened: `const P[:]` / `vec::Vec<P>` with `N` elements per item (e.g. `Vec<[f32; 3]>` positions become `x, y, z, x, y, z, ...`) |
| `Option<T>`, `Result<T, E>` | `option<T>`, `result<T>` (the error's `Display` text is `errmsg`) |
| tuples | Z tuples |
| structs and data-carrying enums | handle structs with methods, plus `free()`; public fields become getter methods |
| fieldless enums | Z `enum`s |
| `impl Fn(A) -> R`, `F: FnMut(...)` | `fn<R(A)>`: a closure or function |
| generic functions and methods | one overload per instantiation listed under `[rust.NAME]` (see below); skipped otherwise |

Generic functions and methods (including `impl Trait` arguments) need concrete types, so the
bridge only exports the instantiations you list in a `[rust.NAME]` section of the project that
declares the dependency. Each key is the item's path from the crate root and each value lists
instantiations separated by `|`. An instantiation gives one Rust type per generic parameter, in
declaration order (`impl Trait` arguments last), separated by commas:

```ini
[deps]
regex = cargo:regex
md = cargo:pulldown-cmark

[rust.regex]
Regex::replace = &str | NoExpand
Regex::replace_all = fn(&Captures) -> String

[rust.md]
html::push_html = Parser
```

Types use Rust syntax: primitives, `&T`, `&mut T`, `[T]`, `[T; N]`, tuples, `String`, `Vec<T>`, `Option<T>`
and the crate's own types (lifetimes may be omitted). A bare type name is looked up in the item's
module first, so `Captures` above means `regex::Captures`, while for `bytes::Regex::replace_all` it
would mean `regex::bytes::Captures`. `fn(A) -> R` stands for a Z callback (`fn<R(A)>`) passed where
Rust takes a closure. Each instantiation becomes one Z overload. Unlisted generic items appear in the
`Not bridged` comment with the key to add, and zc warns about keys that name no generic item.
Changing the section regenerates the bridge.

A handle owns its Rust value when a function returns it by value; call `free()` to drop it.
Handles returned by reference, such as `as_*()` variant accessors on enums, borrow from their owner,
and `free()` on them does nothing. Rust's borrow checker does not see Z code: a `Parser` built from
a `str` must not outlive that text. A value Rust takes by move is passed as a pointer to its
handle (`html::push_html(&out, &parser)`); the call empties the handle (a borrowed handle aborts,
unless the type is `Clone`, in which case it is cloned). Rust standard traits become methods: `clone()`, `to_string()` (`Display`), `debug()`,
`eq()`, `default_()`, and `next()` for iterators. Data-carrying enums get a `kind()` method returning
a `<Name>Kind` Z enum and one `as_<variant>()` accessor per variant. Error messages from `result`s
are not freed. APIs the bridge cannot express (for example trait objects, generic types without
defaults, `async` and `unsafe` functions) are listed in a `Not bridged` comment at the end of the
generated Z module.

Z builds crates in Cargo's release profile with the default features and keeps everything it
generates in the project's build directory under `build/deps/NAME/`: the bridge crate (`bridge/`),
rustdoc output, the Cargo target directory, the generated Z sources (`src/`) and, for C-ABI crates,
the header and `.zgen` binding spec. Cargo manages the crate's Rust dependencies and `Cargo.lock`.

This supports Rust crates on host Linux GNU targets with the native and LLVM backends.
It does not support cross-compilation, the C backend, or publishing projects that declare
Rust dependencies. Only add crates you trust: Cargo can run build scripts and
procedural macros during a build.

## Resolution and `zc.lock`

Resolution picks **one version per package**. Z namespaces are global, so two versions of one
package can never be linked together. For each package, zc takes the version recorded in
`zc.lock` when it still satisfies every requirement, and otherwise the highest version that does
(yanked versions are skipped unless locked). A package's own `[deps]` are followed transitively.
A conflict is an error that names every requirement chain:

```
error: no version of `shapes` satisfies every requirement:
    bad requires shapes 2
    bad -> extra 1.0.0 requires shapes ^1.0
    (available: 1.0.0, 1.1.0, 2.0.0)
```

`zc.lock` sits next to `project.zproj` and should be committed. It records, for each package, the
exact version, its source (`registry+NAME`, `path+DIR`, `git+URL#COMMIT`, `rust+DIR` or `cargo+PACKAGE`), the archive's
SHA-256, and its dependencies:

```toml
[[package]]
name = "extra"
version = "1.0.0"
source = "registry+default"
checksum = "8073d611..."
deps = ["shapes"]
```

The lock wins over newer releases: publishing `shapes 1.2.0` changes nothing until you run
`zc update`. If a registry's checksum for a locked version changes, the build fails. Git
dependencies are pinned to the commit they resolved to, so a moving branch is only followed on
`zc update`.

## Cache and builds

| Location | Contents |
|---|---|
| `$ZC_CACHE` (default `$XDG_CACHE_HOME/z`, else `~/.cache/z`) | cache root |
| `pkg/NAME/NAME-VERSION.zpkg` | downloaded archives (verified against the index SHA-256) |
| `pkg/NAME/VERSION/` | unpacked packages |
| `git/NAME-HASH/` | git clones |
| `build/<triple>/NAME/VERSION/` | registry packages built from source |
| `build/<triple>/git/NAME-COMMIT/` | git packages |
| `index/REGISTRY/NAME.json` | the last index read for each package |

Rust crates (`rust:` and `cargo:`) are not built in the cache: their Cargo build, cbindgen header,
and generated Z package live in the depending project's `build/deps/NAME/` (see above).

For each registry package, zc uses the prebuilt `targets/<triple>/` from the archive when it
exists and its `z_abi` matches the compiler; otherwise it builds the package's sources once for
that triple. `ZC_BUILD_FROM_SOURCE=1` always builds from source. Path dependencies build in place
(into their own `out` dir), incrementally, on every build.

Dependencies are built with the depending project's backend, `cc`, target triple and standard
library. Their `lib_dirs` are added to the project in dependency order (dependents before what
they use), so static archives link correctly. System libraries a package links (`libs = -lm`, or
`cdeps` for prebuilt packages) are passed on to the final link. After each build, the resolved
directories are also written to `<out>/.deps` so that the language server can resolve package
imports without fetching anything.

## Package archives

`zc package` builds a library project (`lib`, `stlib`, or `dylib`) and writes `<out>/pkg/NAME-VERSION.zpkg`, a
`tar.gz` with this layout:

```
zpkg.toml                         manifest (below)
project.zproj                     the project file, for source builds
src/...                           the project's source dirs
targets/<triple>/libNAME.a        lib: the archive and its interfaces
targets/<triple>/sym/*.sym
targets/<triple>/libNAME.so       dylib: the shared object and its interfaces
targets/<triple>/*.sym
```

```toml
name = "shapes"
version = "1.1.0"
description = "..."
license = "MIT"
target = "lib"
z_abi = 1                  # Z ABI version the binaries were built with (see abi.md)
deps = { fmt = "^0.3" }
cdeps = ["m"]              # system libraries consumers must link
targets = ["x86_64-pc-linux-gnu"]
```

Packaging needs `version = MAJOR.MINOR.PATCH` under `[project]`. A package may only depend on
registry packages, not on `path:` or `git:` sources. `description` and `license` come from
`[project]` too. `.sym` files are per target because type layouts and some C typedefs differ
between targets.

## Registries

A registry is a static tree that can be served by any web server, or used directly as a
directory:

```
index/NAME.json                   every version: deps, sha256, z_abi, yanked
pkg/NAME/NAME-VERSION.zpkg
```

```json
{
  "name": "shapes",
  "versions": [
    { "version": "1.0.0", "deps": {}, "sha256": "...", "z_abi": 1 },
    { "version": "1.1.0", "deps": {}, "sha256": "...", "z_abi": 1, "yanked": true }
  ]
}
```

Registries are named in `~/.config/z/registries` (`$ZC_CONFIG/registries` or
`$XDG_CONFIG_HOME/z/registries` if set). `default` is the official registry,
[wk1093/zregistry](https://github.com/wk1093/zregistry), unless the config file or
`$ZC_REGISTRY` overrides it:

```ini
[registries]
default = https://pkg.example.org/z
company = /srv/z-registry           ; a plain directory or file:// URL
```

`http(s)` registries are read with `curl`. A dependency without `registry = ...` comes from
`default`, and a registry package's own dependencies come from the same registry it does. To yank a
version, set `"yanked": true` in its index entry: it stays usable for projects that already
locked it.

### Git-based registries

A registry URL that starts with `git+`, ends with `.git`, or points at a local Git repository is
cloned into `$ZC_CACHE/registry/<name>-<hash>/` and refreshed on demand. Its `index/<name>.json`
entries support two source modes alongside `.zpkg` archives:

```json
{
  "name": "glfw",
  "description": "GLFW bindings for Z",
  "license": "Zlib",
  "versions": [
    {
      "version": "0.1.0",
      "source": "in-tree",
      "path": "packages/glfw",
      "deps": {}
    }
  ]
}
```

```json
{
  "name": "ext",
  "description": "External community library",
  "license": "MIT",
  "versions": [
    {
      "version": "1.0.0",
      "source": "git",
      "git": "https://github.com/user/ext.git",
      "rev": "v1.0.0",
      "subdir": "pkg",
      "deps": {}
    }
  ]
}
```

- **`in-tree`**: lives directly inside the registry repository (default `packages/<name>`). Optional
  `rev` pins a version to a tag or commit inside the registry repo. Without it, a fresh resolution
  uses the registry's `HEAD`. The resolved commit is recorded in `zc.lock` as
  `registry+<name>+in-tree#<commit>`.
- **`git`**: points at an external Git repository at the pinned `rev` (tag or commit SHA), with an
  optional `subdir` when `project.zproj` is not at the repository root. Locked in `zc.lock` as
  `git+<url>#<commit>`.

The official registry, [wk1093/zregistry](https://github.com/wk1093/zregistry), is a Git
registry of this kind.

### Versioned recipes

A Git registry can use one in-tree recipe for versions that don't have individual index entries:

```json
{
  "name": "glfw",
  "versioned": { "path": "packages/glfw", "default": "3.5.1" }
}
```

For a package with `versioned`, a literal dependency such as `glfw = 3.3.10` selects
that exact input. `MAJOR.MINOR` is passed as written, not padded with `.0`. Listed
`versions` still take precedence for matching inputs. Ranges such as `^3.3` can match
listed versions, the default, or a compatible locked version; they don't discover
upstream tags. Different projects may choose different versions, but a build still
resolves only one version of a package.

The recipe's `project.zproj` can omit `[project] version`. The selected version becomes
the effective version and is available as `$ZC_VERSION` in hooks and C-library build
commands. A GLFW-style recipe can set `[clib.glfw] rev = refs/tags/{version}`; a loader
recipe can pass `$ZC_VERSION` to its generator instead. `zc.lock` pins both the recipe
commit and any Git `[clib]` commits (`clib_commits`, in declaration order).
`zc update glfw` refreshes those commits without changing a literal version request.
`zc add glfw` uses the optional `default` if one is declared.

## Commands

| Command | Effect |
|---|---|
| `zc add NAME[@REQ]` | add `NAME = REQ` to `[deps]` (default `^` + the newest version) and update `zc.lock` |
| `zc add NAME --path=DIR` / `--git=URL[#rev]` | add a path or git dependency |
| `zc add NAME --registry=R` | add a dependency from a named registry |
| `zc add-c NAME --git=URL[#rev]` | declare a `[clib.NAME]` C library, build it and write `src/NAME.zgen` (see [C libraries](./build-system.md#clibname-c-libraries)) |
| `zc update [NAME...]` | re-resolve ignoring the lock (for every package or `[clib]` pin, or just NAMEs) and rewrite `zc.lock` |
| `zc fetch [project]` | download and build every dependency (later builds work offline) |
| `zc fetch z:NAME[@REQ]` | download a registry package into the cache and print its directory |
| `zc install z:NAME[@REQ]` | build and install a registry package (see [below](#installing-packages)) |
| `zc package [project]` | build and write `<out>/pkg/NAME-VERSION.zpkg`, printing its SHA-256 |
| `zc publish [project] [--registry=R]` | package, copy the archive into a local registry and add its index entry |

`add` and `update` take `--project=P`; the other commands take the project as a positional
argument. All default to the current directory. `publish` writes to registries that are
directories (or `file://`). For an HTTP registry, publish to a local copy of its tree and upload
that. Publishing an existing version is an error: bump `[project] version` instead.

A package whose project declares [`[clib.NAME]`](./build-system.md#clibname-c-libraries)
sections builds those C libraries from its pinned sources when it is built as a dependency, and
bundles them into its archives, so a binding package can be just a `project.zproj` and `.zgen`
files.

## Relationship to `zc install`

`zc install` copies a library into a prefix (`/usr/local/lib/z` or `~/.local/lib/z` with `sym/`, found through
the default `dylib_dirs`) for every project on the machine. It stays the low-level mechanism for
system-wide libraries. Packages are per project, pinned by `zc.lock`, and never written outside
the cache. A project can opt in to installing its
dependencies with it through `[install] deps = true` (see
[`[install]`](./build-system.md#install)). `zc install` reuses what the last `zc build` resolved,
so `zc build && sudo zc install` never resolves or fetches packages as root.

### Installing packages

`zc install z:NAME[@REQ]` installs a package straight from the registries, without a project
that depends on it:

```sh
zc install z:docgen            # the newest version, into ~/.local
zc install z:markdown@^0.1     # a library and its dependencies
sudo zc install z:regsite      # into /usr/local
```

zc resolves `NAME` like a dependency (same registries and version requirements), fetches it
into the cache and builds it there. An executable links its registry dependencies statically,
so it keeps working when the cache is cleared. A library installs its dependencies along with
it (as with `[install] deps = true`). Under `sudo`, the package is fetched and built as
`$SUDO_USER`, and root only copies the files. Versioned recipes such as `glfw` can only be used
as dependencies. `zc uninstall NAME` removes the package again.

`zc fetch z:NAME[@REQ]` stops after fetching and prints the package's directory in the cache.

## Not implemented yet

- Multi-target archives: `zc package` writes `targets/` for one triple (the host, or
  `--triple`). Other targets build from source.
- Signing packages and indexes (minisign or sigstore) on top of the SHA-256 checksums.
- Features or optional dependencies.
- Backtracking resolution: zc picks the best version per package and reports a conflict rather
  than trying older versions of other packages to avoid it.
