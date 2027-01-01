# Z Language Documentation

Z is an experimental systems language that is a superset of C. It adds modules, name mangling,
overloading, methods, `result`/`option` types and generics. The self-hosted compiler `zc`
type checks Z, lowers it to its own IR (ZIR) and generates code with LLVM, or emits C for any C
compiler.

## Contents

| Document | Topics |
|---|---|
| [Getting Started](./getting-started.md) | building `zc`, first project, CLI commands and flags |
| [Syntax](./syntax.md) | lexical structure, what is C and what is new, unsupported constructs |
| [Modules](./modules.md) | `ns`, `import`, aliases, visibility, `.sym` files, library lookup |
| [Types](./types.md) | built-in types, structs/unions/enums/typedefs, field tags, `result`/`option`, generics |
| [Functions](./functions.md) | declarations, overloading and resolution, methods, function pointers, C variadics |
| [Variadics](./variadics.md) | typed Z variadic functions |
| [Macros](./macros.md) | `#Xdefine`, `#define`, `cdep` |
| [C Interop](./c-interop.md) | `c::`, `cdep`, calling C and being called from C, linking, bindgen |
| [Serialization](./serialization.md) | field tags, `z::json`, `z::toml`, `z::yaml`, `z::msgpack`, `z::serial` nodes, custom formats |
| [Error Handling](./error-handling.md) | `result<T>`, `option<T>`, `.unwrap()`, `unwrap_or`, idioms |
| [Standard Library](./stdlib.md) | `z`, `z::io`, `z::vec`, `z::fmt`, `z::string`, `z::map`, `z::fs`, `z::path`, `z::alloc`, `z::json`, … |
| [Build System](./build-system.md) | every `project.zproj` key, targets, incremental builds, backends, install |
| [Testing](./testing.md) | `test` blocks, `expect`, `zc test` |
| [Diagnostics](./diagnostics.md) | error format, source mapping, color |
| [Tooling](./tooling.md) | language server, `zc fmt`, VS Code extension, release archives |
| [Packages and Registries](./registry.md) | `[deps]`, `zc.lock`, the package cache, registries, `zc add/update/fetch/package/publish` |
| [ABI](./abi.md) | name mangling and binary interface |

## Z in 5 minutes

A project is a directory with a `project.zproj` file and a `src/` directory:

```ini
[project]
name = demo
target = exe

[build]
src = src
out = build
lib_dirs = /path/to/zc/zstd/build
```

Each file is a module. Its namespace is the project name plus the file name, so `src/shapes.z`
is `demo::shapes`:

```c
// src/shapes.z
struct Rect { int w; int h; };

int Rect::area() { return self->w * self->h; }   // a method: `self` is a Rect*
```

`src/main.z` imports it and the standard library:

```c
import z;
import z::io;
import z::vec;
import shapes;                     // accessed as shapes::...

result<int> checked_div(int a, int b) {
    if (b == 0) return err("division by zero");
    return ok(a / b);
}

int c::main() {                    // c:: = unmangled C symbol
    shapes::Rect r = { 3, 4 };
    io::println("{}", r.area());                   // 12

    vec::Vec<int> squares = vec::Vec<int>::new();   // generic struct + exported macro
    for (int i = 1; i <= 3; i++) squares.push(i * i);
    io::println("{}", squares.get(2));             // 9
    squares.free();

    result<int> q = checked_div(1, 0);
    if (q.error) io::printf("error: %s\n", q.errmsg);   // error: division by zero
    return 0;
}
```

```sh
zc run .
```

Key points:

- **It's C.** Statements, expressions, pointers, structs and the preprocessor all work as in C.
  You can write `Rect` instead of `struct Rect`. `bool` and `null` are built in.
- **Modules.** `import a::b;` gives you `b::name`. `import a::b as x;` gives `x::name`, and
  `import a::b as ::;` gives unqualified names. `export import a::b as ::;` re-exports `a::b`'s
  names as part of the current module. Non-`static` functions and globals are exported with
  mangled names. See [Modules](./modules.md).
- **C interop.** `cdep "stdio.h";` includes a header, and its contents are available as
  `c::printf` and so on. Names written `c::name` are never mangled. See
  [C Interop](./c-interop.md).
- **Overloading.** Overloads are resolved from the static types of the arguments, including casts and
  arithmetic. See [Functions](./functions.md#overloading).
- **Errors.** `result<T>` holds `.error`, `.errmsg` and `.val`. Create one with
  `return ok(v);` or `return err("msg");`. See [Error Handling](./error-handling.md).
- **Generics.** `generic<T> { struct Box { T v; }; }` templates with inference, constraints
  (`T: integer`, `interface`s) and generic methods; use `Box<int>` or `max(1, 2)`. See
  [Types](./types.md#generics).

## Known limitations

- When an argument's type still cannot be inferred (for example a macro expansion), overload
  resolution falls back to the first-declared overload ([details](./functions.md#resolution)).
- Features that are not implemented yet are listed in [Syntax](./syntax.md#not-supported).
