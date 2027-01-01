# ZC Language Support

Minimal VS Code syntax extension for `.z` files, with a local LSP client.

It layers Z syntax on top of the C grammar:
- `syntaxes/zc.tmLanguage.json` is the built-in `source.c` grammar.
- `syntaxes/zc.injection.tmLanguage.json` holds the Z additions. It is injected into every scope of
  a `.z` file except strings and comments, so the rules also apply inside function bodies and
  struct blocks. It covers:
  - modules: `ns`, `import ... as`, `cdep`, `export`, `cextern`, `using namespace`;
  - `defer`, `self`/`Self`, `interface`, `enum class`, and `test "name" { expect(...); }`;
  - generics: `generic<T: C>` headers and `Name<T>` type arguments, including `Vec<T>::new()`;
  - `static T Type::name()` static functions and `operator+` overloads;
  - typed variadic packs (`...args`), and `result<T>`/`option<T>` with `ok`, `err`, `some`,
    `none` and `unwrap_or`;
  - `#Xdefine` macros (with `__VA_ARGS__`/`__VA_OPT__`), qualified `ns::name` paths (`c::` is
    highlighted separately), and struct field tags in backticks.
- Runs the native ZC language server for diagnostics while editing
- Hover shows declaration signatures and nearby Doxygen-style docs from library sources or the
  docs shipped by `zc install`. When working from a Z checkout, use its built `zstd/build` as
  `ZC_LIB_DIR` or a project library directory. For generated bindings, enable `import_docs = true`
  in the binding config and rebuild.
- IntelliSense shows fields and instance methods after `value.` or `ptr->` for declared struct
  types, even before a member name is typed. Use `Type::` for type-qualified calls, or
  **Trigger Suggest** (Ctrl+Space by default) to open the list manually.
- Go to definition (Ctrl+click / F12) through the language server: locals, parameters, globals,
  functions, structs, enums, typedefs, macros, methods (`v.push`), and `alias::name` paths into
  imported modules (including library sources such as zstd, found via the `project.zproj` next to
  a `lib_dirs` entry)

## Language server

In trusted workspaces, the extension starts `zc lsp` using `zc` on `PATH`. If you built the compiler in this repository and haven't installed it on `PATH`, set `zc.languageServer.command` to `${workspaceFolder}/build/zc`. Other servers can be configured using:

- `zc.languageServer.command`
- `zc.languageServer.args`
- `zc.languageServer.cwd`

Build the project and its dependencies first to generate import metadata. After rebuilding `zc`, run **Developer: Reload Window** (or restart VS Code) so the extension starts the new server. Leave `zc.languageServer.command` empty to disable the client; syntax highlighting does not require the server.

## Run locally

1. Open this folder in VS Code.
2. Run `npm install` in `vscode-zc-syntax`.
3. Press `F5` to launch an Extension Development Host.
4. Open a `.z` file in the dev host.

## Package (optional)

```sh
npm i -g @vscode/vsce
cd vscode-zc-syntax
vsce package
```

Install the generated `.vsix` from VS Code: Extensions view -> `...` -> Install from VSIX.
