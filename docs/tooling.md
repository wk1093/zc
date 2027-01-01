# Tooling

## Language server (`zc lsp`)

`zc lsp` (or `zc lsp --stdio`) runs a Language Server Protocol server over standard input and output
(JSON-RPC with `Content-Length` framing).

**Capabilities:**

```json
{
  "textDocumentSync": { "openClose": true, "change": 1, "save": true },
  "definitionProvider": true,
  "hoverProvider": true,
  "documentFormattingProvider": true,
  "completionProvider": { "triggerCharacters": [".", ":", ">"] }
}
```

| Message | Handling |
|---|---|
| `initialize`, `shutdown`, `exit` | standard lifecycle |
| `textDocument/didOpen`, `didChange` (full-text sync), `didSave`, `didClose` | re-checks the document and publishes diagnostics |
| `textDocument/publishDiagnostics` (sent) | diagnostics with `source: "zc"`. Errors have severity 1, warnings severity 2 |
| `textDocument/definition` | go to definition (Ctrl+click / F12 in VS Code) |
| `textDocument/hover` | the declaration under the cursor (type of a local/field, signature of a function or method, struct/enum definition) as Markdown |
| `textDocument/completion` | fields and instance methods after `.`/`->` for declared struct types, even on an unfinished line; names after `module::`/`Type::`; otherwise locals, file-level names and imported modules |
| `textDocument/formatting` | [`zc fmt`](#formatter-zc-fmt) on the buffer, as one whole-document edit |

How a document is checked:

1. The server finds the nearest `project.zproj` by walking up from the file's directory. It uses
   the project's name, `include_dirs`, `lib_dirs`, and the `-D`, `-U` and `-std=` options from
   `cflags`, plus the C header directories that imported libraries record for their bundled
   [C libraries](./c-interop.md).
2. It parses and type checks the **unsaved** buffer like `zc build` does and reports
   [syntax errors](./diagnostics.md#syntax-errors) and [type errors](./diagnostics.md#type-errors)
   at their source location. No code is generated.

Requirements and limits:

- Build the project and its dependencies first. The server reads the `.sym`/archive metadata of
  imported modules but never builds or writes artifacts itself.
- Keep a `clang` matching libclang on `PATH` so its built-in headers are found.
- Hover and completion use the same name resolution as go to definition (below).

Go to definition resolves the name under the cursor, using open, unsaved buffers where available:

- locals and parameters of the enclosing function;
- functions, globals, structs, unions, enums, enumerators, typedefs, `#define`/`#Xdefine` macros
  and generic structs in the current file;
- names from the file's own namespace and from imported modules, including qualified names
  (`geom::area`, `demo::geom::area`), aliases (`import x as g;`), `import x as ::;` and
  `using namespace`;
- methods and fields through `.`/`->`, and `Type::method`;
- the module part of a qualified name (`geom` in `geom::area`) or of an `import`, which opens the
  module's file.

Modules are looked up in the project's `src` and, for libraries in `lib_dirs`/`dylib_dirs` and
`[deps]` packages (as recorded in `<out>/.deps` by the last build), in the library's own project
directory if its sources are available. Otherwise, the server can use the
documented declarations written by `zc install` under the library directory's `doc/` folder.
For `[deps]` packages without a project directory, such as registry and git packages, it uses
the API docs each dependency build writes to its own `doc/` folder (see
[Installing](./build-system.md)).
For example, point `ZC_LIB_DIR` or `[build] lib_dirs` at the installed standard library directory
or at the checkout's `zstd/build` when developing Z. Generated modules for `.zgen` are read from
the build output before installation; set `import_docs = true` in the `.zgen` file to copy the C
header's documentation comments into them. Direct `c::` names are not resolved.

For hover documentation, put a Doxygen `/** ... */`, `/*! ... */`, `///`, or `//!` comment
immediately above the declaration. The server renders common tags such as `@brief`, `@param`,
`@return`, `@note`, and `@warning` as Markdown; `\` commands are also accepted. Existing plain
`//` comments still appear on hover. Use [`import_docs`](./c-interop.md#bindgen) to bring
documentation from a C header into its generated Z wrappers.

## Formatter (`zc fmt`)

```sh
zc fmt                 # format every .z file under src/ (or . if there is no src/)
zc fmt src/a.z lib/    # files and directories (recursively)
zc fmt --check         # change nothing; list unformatted files and exit 1 if there are any
zc fmt -               # stdin to stdout
```

The formatter changes **only whitespace**, so it cannot change the meaning of a program:

- re-indents with 4 spaces from the bracket structure; `case`/`default` labels align with their
  `switch`, and goto labels go to column 0;
- continuation lines (a statement split over several lines) keep their alignment relative to
  the line that starts the statement, indented at least 4 more;
- removes trailing whitespace, collapses runs of blank lines into one, and ends the file with
  exactly one newline.

It keeps everything else as written: line breaks, spacing inside a line, preprocessor lines,
and the contents of strings and multi-line comments. Formatting is idempotent. To exclude a region:

```c
// zc-fmt: off
int table[] = { 1, 0,
                0, 1 };
// zc-fmt: on
```

Directories named `build` and hidden directories are skipped.

## Release archives

`scripts/release.sh` builds one archive per target triple:

```sh
scripts/release.sh                                  # host + aarch64-linux-gnu + riscv64-linux-gnu + x86_64-w64-mingw32
scripts/release.sh --version 0.3.0 --out /tmp/rel x86_64-linux-gnu aarch64-linux-gnu
```

Each `zc-VERSION-TRIPLE.tar.gz` contains:

```
zc-VERSION-TRIPLE/
  bin/zc               the compiler (see below)
  lib/z/libzlang.a     the standard library, built for TRIPLE
  lib/z/sym/*.sym      its module interfaces
  share/doc/z/         this documentation
```

A `zc` in `<prefix>/bin` automatically uses `<prefix>/lib/z` as `lib_dirs` for projects that set
none (`$ZC_LIB_DIR` overrides this). After extracting, `zc build` works without configuration.

| Option / variable | Meaning |
|---|---|
| `--version V` | version in the archive name (default: `git describe --tags --always`) |
| `--out DIR` | output directory (default `dist/`) |
| `--zc PATH` | compiler used for the builds (default `build/zc`) |
| `CC_<triple>` | C compiler for a triple, dashes as underscores (`CC_aarch64_linux_gnu=...`). Default: `$CC`/`gcc` for the host, else `<triple>-gcc` if installed, else `clang` |
| `SYSROOT_<triple>` | sysroot with the target's libclang and json-c, needed to cross-build the compiler itself |

The standard library is cross-built for every triple. The compiler binary needs libclang and
json-c for the target. Without `SYSROOT_<triple>`, a non-host archive contains only the standard
library. That is what a cross-compiling host `zc` needs (`lib_dirs = .../zc-V-TRIPLE/lib/z`). A
triple whose C headers are missing (for example riscv64 without a sysroot) is skipped, and the
error is printed.

## VS Code extension

The repository includes a VS Code extension in `vscode-zc-syntax/`:

- language `zc` for `.z` files, and `zc-config` for `.zgen` and `.zproj` files;
- TextMate grammars layered on the built-in C grammar. They highlight `ns`, `import`, `as`,
  `cdep`, `#Xdefine`, `a::b` qualified names and `result<T>`/`ok`/`err`;
- a "ZC Default" color theme;
- an LSP client that starts `zc lsp`, and the command **ZC: Restart Language Server**
  (`zc.restartLanguageServer`).

| Setting | Default | Description |
|---|---|---|
| `zc.languageServer.command` | `zc` | Server executable. Set it to `${workspaceFolder}/build/zc` to use an uninstalled build. If empty, the server is disabled. |
| `zc.languageServer.args` | `["lsp"]` | Arguments. `${workspaceFolder}` is expanded. |
| `zc.languageServer.cwd` | `${workspaceFolder}` | Working directory. |

The language server runs only in **trusted** workspaces. Syntax highlighting works everywhere.

**Run from source:** open `vscode-zc-syntax/` in VS Code, run `npm install`, then press `F5`.

**Package:**

```sh
npm i -g @vscode/vsce
cd vscode-zc-syntax
vsce package       # then: Extensions view → … → Install from VSIX
```

## Other CLI helpers

| Command | Use |
|---|---|
| `zc translate file.z` | print the C generated for one file ([Getting Started](./getting-started.md#zc-translate)) |
| `zc mangle ns::name` / `zc demangle _Z...` | convert symbol names ([ABI](./abi.md)) |
| `zc bindgen cfg.zgen [--stdout]` | generate Z bindings for C headers ([C Interop](./c-interop.md#bindgen)) |
| `zc build --emit-llvm` / `--emit-zir` | keep LLVM IR / ZIR in `build/obj/` |
| `zc build -j N` | build up to N modules at once (default: every CPU core) |

## Testing the compiler

`test/run.sh` builds the standard library with the compiler under test, then runs every test on
every backend in parallel:

```sh
test/run.sh                      # all tests, backends llvm and c
test/run.sh cases/generics vec   # only tests whose name contains one of the filters
test/run.sh --backends=llvm -v   # one backend, print every failure log
test/run.sh --selfhost           # also check that stage 2 and stage 3 of zc are identical
test/run.sh --bless cases/new    # record the current output as the expected output
```

Other options: `--zc=PATH` (default `build/zc`), `-j N`, `--no-lsp`, `--keep` (keep the work
directory; it is always kept when something fails).

To test a cross target, pass its triple, C compiler and a runner for its executables (scripted
tests are skipped):

```sh
test/run.sh --backends="llvm native" --triple=aarch64-linux-gnu --cc=aarch64-linux-gnu-gcc \
    --runner="qemu-aarch64 -L /usr/aarch64-linux-gnu"
```

`ZSTD_BACKEND=native` builds the standard library used by the tests with the native backend.

There are two kinds of test:

- **Cases**, `test/cases/NAME.z`: a single-file program. Its expected stdout is `NAME.out`
  (pointer values such as `0x7ffd…` are compared as `0xADDR`). Comment directives adjust it:

  | Directive | Meaning |
  |---|---|
  | `// @backends: llvm c` | run only on these backends |
  | `// @libs: -lm` | extra libraries |
  | `// @exit: 3` | expected exit status (default 0) |
  | `// @error` | the build must fail; every line of `NAME.err` must appear in the build output |

  Cases named `doc-*` are examples copied from these docs.
- **Projects**, `test/NAME/` with a `test.conf` (`key = value` lines):

  | Key | Meaning |
  |---|---|
  | `kind` | `run` (build and compare stdout with `expected.out`), `build`, `error` (compare with `expected.err`), `unit` (link the compiler's sources with `src/main.z`), `script` (`run.sh ZC TRIPLE CC`), `ztest` (`zc build` must succeed; then `zc test --no-run`, and the test binary's output is compared with `expected.out`) |
  | `depends` | other projects in `test/` to build first, e.g. a library |
  | `backends`, `exit`, `triple`, `cc` | as above / arguments for `script` |

The LSP test (`test/lsp.mjs`) runs too when `node` is installed. CI
(`.github/workflows/ci.yml`) bootstraps the compiler, rebuilds it with itself and runs
`test/run.sh --selfhost`.
