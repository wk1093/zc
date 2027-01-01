# Modules

Every Z source file is a module with a namespace. Non-`static` functions and globals are
[mangled](./abi.md) with that namespace and exported; other modules reach them with `import`.

## Files and namespaces

The project's `name` (from `project.zproj`) is the root namespace. A file's namespace is
determined as follows:

| File contents | Namespace (project `demo`) |
|---|---|
| no `ns` declaration, `src/geom.z` | `demo::geom` (project name + file stem) |
| `ns util::text;` | `demo::util::text` |
| `ns demo::util::text;` | `demo::util::text` (already prefixed, so it is kept as written) |
| `ns ::;` | `demo` (the project root) |

Only the first `ns` declaration in a file counts. `src/main.z` without an `ns` is `demo::main`.

A file in a subdirectory of `src` without an `ns` declaration takes its namespace from its path:
`src/util/text.z` is `demo::util::text`.

## Imports

```c
// src/main.z
import z::io;                 // standard library module z::io -> io::...
import geom;                  // project module demo::geom    -> geom::...
import demo::geom as g;       // same module, alias           -> g::...
import util::text as ::;      // no qualifier                 -> shout(...)

int c::main() {
    io::println("{}", geom::area(3, 4));
    io::println("{}", g::area(2, 5));
    io::println("{}", shout("hi"));
    geom::calls = geom::calls + 1;
    io::println("{}", geom::calls);
    return 0;
}
```

```c
// src/geom.z  (namespace demo::geom)
static int helper(int w, int h) { return w * h; }   // private to this file

int calls = 0;                                       // exported global

int area(int w, int h) {
    calls++;
    return helper(w, h);
}
```

```c
// src/util/text.z
ns util::text;

const char *shout(const char *s) { return s; }
```

Rules:

- `import a::b::c;` makes the module's names available **only** through the last component:
  `c::name`. The fully qualified spelling (`a::b::c::name`) is *not* accepted in expressions.
- `import a::b::c as x;` makes them available as `x::name`.
- `import a::b::c as ::;` makes them available unqualified.
- Within a project, an import is resolved first as written and then with the project name
  prefixed, so `import geom;` and `import demo::geom;` both find `src/geom.z`.
- Imported structs, typedefs, globals, [`#Xdefine` macros](./macros.md) and
  [generics](./types.md#generics) are qualified the same way (`shapes::Circle`, `vec::Vec<int>`,
  `vec::Vec<int>::new()`).
- `import z;` imports the root of the standard library (`z::malloc`, `z::free`, …).
- Within a file, functions must be declared before they are used, as in C.

### Visibility

| Declaration | Exported? |
|---|---|
| `int f(...) { }` | yes, mangled (`_ZN4demo4geom_F4areaiPiiE`) |
| `static int f(...) { }` | no |
| `int counter = 0;` | yes, as a mangled global |
| `static int counter;` | no |
| `struct S { }`, `typedef ...` | yes (recorded in metadata) |
| `enum E { ... }` | yes — importers use `mod::E` and `mod::E::Variant` |
| `enum class E { ... }` | yes — `mod::E`, `mod::E::Variant` |
| `const int N = 8;` | yes — importers see a compile-time constant (`mod::N`, usable in array sizes) |
| `inline int f(...) { }` | yes — the body travels in the `.sym` file and is compiled into each importer |
| `#Xdefine NAME ...` | yes |
| `#define NAME ...` | no |
| `cdep "h.h";` / `export cdep "h.h";` | no / yes (importers also get the header) |
| `int c::name(...) { }` | yes, as the unmangled C symbol `name` (see [C Interop](./c-interop.md)) |

Exported `inline` functions (and methods) are compiled in the importer, but names inside the body
resolve in the exporting module, so they never capture the importer's identifiers. They may call
the module's public functions but not its `static` ones (that is a compile error pointing into
the exporter's source).

### `using namespace`

`using namespace x;` lets the rest of the file drop the `x::` prefix of an imported namespace.
For example, after `using namespace demo;`, `geom::area(...)` resolves like `demo::geom::area(...)`.
To bring a module's names in fully unqualified, use `import x as ::;`.

## Symbol files (`.sym`)

Each module's public interface is written to a text `.sym` file named after its namespace
(`demo::geom` → `demo.geom.sym`):

```
GLOBAL _ZN4demo4geom_G5callsiE
FUNCTION _ZN4demo4geom_F4areaiPiiE
```

Other line kinds are `LIB` (shared object name), `NATIVE`, `CDEP` (exported headers), `STRUCT`,
`TYPEDEF` and `MACRO`. For `exe` and `lib` targets they are written to
`build/sym/`; for `dylib` targets they sit next to the `.so` in `build/` and are what
`zc install` publishes. Static archives also embed the same metadata in the `.a` file, so a
library can be consumed from the archive alone.

## Finding libraries

When resolving `import` declarations for modules outside the project, `zc` searches:

1. each `lib_dirs` entry, its `sym/` and `_gen/` subdirectories, and the metadata embedded in
   `.a` archives found there;
2. each `dylib_dirs` entry (default `$ZC_DYLIB_DIR`, else `/usr/local/lib/z` and `/usr/lib/z`) and
   its `sym/` subdirectory, for installed `.sym` files and `lib*.so`/`lib*.a` files;
3. the directories of the project's [package dependencies](./registry.md), which are added to
   `lib_dirs`.

At link time **every** `.a` file directly inside a `lib_dirs` directory is linked. Shared libraries
are linked only if one of their namespaces is imported, and their directory is added to the
executable's `rpath`. Pointing `lib_dirs` at another project's `build/` directory is enough to use
it:

```ini
[build]
lib_dirs = /path/to/zc/zstd/build, ../mylib/build
```

See [Build System](./build-system.md) for the full list of project keys.
