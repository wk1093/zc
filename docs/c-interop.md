# C Interoperability

Z compiles to C, so it can use C libraries directly. In both directions the bridge is the
`c::` namespace: a name written `c::name` is the plain, **unmangled** C symbol `name`.

## Using C headers: `cdep`

```c
cdep "stdio.h";
cdep "string.h";
cdep "time.h";
cdep "unistd.h";
cdep "stdlib.h";

extern int c::optind;                     // declare a C global

int c::main() {
    c::FILE *out = c::stdout;             // C types, globals, functions
    c::fprintf(out, "%zu\n", c::strlen("hello"));
    c::struct_tm when;                    // struct tm
    c::memset(&when, 0, sizeof(when));
    when.tm_year = 124;
    c::printf("%d %d\n", when.tm_year + 1900, c::optind);
    return 0;
}
```

- `cdep "header.h";` makes the declarations of `<header.h>` available. The header is read with
  libclang and found on the C compiler's include path plus the project's `include_dirs`. A
  missing header is reported at the `cdep` line.
- `#include <header.h>` also works. It applies to the current file only, and its functions and
  typedefs can be used without the `c::` prefix (`strlen(s)`, `FILE *f`). `cdep` remains the usual choice
  because it can be exported.
- Everything the header declares is reachable as `c::name`: functions, globals, typedefs
  (`c::FILE`, `c::va_list`) and macros (`c::va_arg`, `c::stdout`, `c::EOF`). Without a `cdep` that
  declares the name, `c::puts(...)` fails with `use of undeclared identifier`.
- Tagged C types are written with an underscore: `c::struct_tm` → `struct tm`,
  `c::union_x` → `union x`, `c::enum_x` → `enum x`.
- `cdep` applies to the current file. `export cdep "h.h";` also applies to every module that
  imports this one. For example, `z::io` exports `stdio.h` and `stdlib.h`, so any module that does
  `import z::io;` can also call `c::printf`.
- Header macros work like in C: object-like macros (`c::EOF`, `c::INT_MAX`), function-like
  macros (`c::MAX(a, b)`, `c::va_arg(ap, int)`), macros that expand to other macros, and
  statement-like macros (`do { ... } while (0)`, `({ ... })`). A macro that expands to an
  [unsupported construct](./syntax.md#not-supported) such as `_Generic` is an error where it is
  used (``C macro `NAME` cannot be used: `_Generic` is not supported; ...``).
- `static inline` functions defined in headers are compiled into the module that calls them, on
  both backends. Their bodies are plain C without statement expressions, case ranges, VLAs or
  the other [unsupported constructs](./syntax.md#not-supported); an error is reported only for
  functions that are actually called.
- Macros defined in `cflags` (e.g. `-DFACTOR=3`) can be used directly in Z code.

## Defining C-visible symbols

A definition with a `c::` name is emitted unmangled. This is how you write `main`, callbacks
and functions or globals meant to be called from C:

```c
int c::exported_counter = 5;                      // global `exported_counter`
int c::zc_add(int a, int b) { return a + b; }     // function `zc_add`

static int c::compare_ints(const void *a, const void *b) {   // file-local, unmangled
    return *(const int *)a - *(const int *)b;
}

int c::main() {
    int nums[] = { 3, 1, 2 };
    c::qsort(nums, 3, sizeof(int), c::compare_ints);
    c::printf("%d %d %d %d\n", nums[0], nums[1], nums[2], c::zc_add(c::exported_counter, 1));
    return 0;
}
```

(with `cdep "stdio.h"; cdep "stdlib.h";`). Use a C-named function when C code expects a callback
with a fixed, unmangled symbol name.

### `cextern { }`

A `cextern` block declares C functions, globals and struct tags by hand, without a header. The
declarations are reachable as `c::name`:

```c
cextern {
    int printf(const char *fmt, ...);
    unsigned long strlen(const char *s);
    struct tm;
}
int c::main() { c::printf("%lu\n", c::strlen("four")); return 0; }
```

This is useful for a handful of symbols, or for libraries without usable headers.

### Calling Z from C

Build a `target = stlib` project that defines C-named functions, then link the archive from C:

```c
// src/main.z in project "zmath" (target = stlib, output = zmath)
int c::zmath_add(int a, int b) { return a + b; }
```

```c
// use.c
#include <stdio.h>
int zmath_add(int a, int b);
int main(void) { printf("%d\n", zmath_add(2, 3)); return 0; }
```

```sh
zc build zmath
cc use.c -Lzmath/build -lzmath -o use
```

Ordinary (mangled) Z functions can also be called from C through their mangled names, e.g.
`_ZN4demo4geom_F4areaiPiiE`; `zc mangle`/`zc demangle` help with this. The encoding is described
in [ABI](./abi.md).

## Linking C libraries

```ini
[build]
include_dirs = vendor/include          ; -I for cdep headers
libs = vendor/libvend.a, -lm           ; archives/shared objects or raw linker flags
cflags = -O2 -DFACTOR=3                ; passed to the C compiler / preprocessor
ldflags = -lm                          ; passed to the linker
```

```c
cdep "stdio.h";
cdep "vend.h";
cdep "math.h";

int c::main() {
    int x = c::vend_mul(6, 7) * FACTOR;
    double s = c::sqrt(2.0);
    c::printf("%d %f\n", x, s);
    return 0;
}
```

Relative paths are resolved from the project file. Entries in `libs` that start with `-` or `/`
are passed through unchanged. See [Build System](./build-system.md).

## bindgen

`zc bindgen` turns C headers into a Z module of thin wrappers. This gives the C functions real Z
names (overloadable, importable, qualified by module) instead of `c::` names. Config files use the
`.zgen` extension:

```ini
[bindgen]
module = demo::cmath        ; required: namespace of the generated module
headers = math.h            ; required: comma-separated
include_dirs =              ; extra -I directories
defines =                   ; extra -D definitions
allow = sqrt, pow           ; only these symbols (empty = all); names or regexes
deny =                      ; skip these symbols; names or regexes
include_inline =            ; also wrap these inline-only functions; names or regexes
import_macros = false       ; opt in to exporting C #define macros
import_docs = false         ; opt in to copying leading Doxygen function comments
prepend_comment = true      ; "// generated by zc bindgen" header
; output = out.z            ; optional, relative to the config file
```

**Inside a project**, put the `.zgen` file in a source directory. Every build regenerates it into
`build/_gen/<name>.z`. If a `.z` file in the same directory has the same name, the `.zgen` takes
precedence. The module is then imported like any other:

```c
import z::io;
import cmath;

int c::main() {
    double r = cmath::sqrt(16.0);
    io::println("{}", r);     // 4.000000
    return 0;
}
```

(with `ldflags = -lm`). The generated module looks like:

```c
// generated by zc bindgen; edit config and regenerate
ns demo::cmath;

export cdep "math.h";

double pow(double __x, double __y) {
    return c::pow(__x, __y);
}

double sqrt(double __x) {
    return c::sqrt(__x);
}
```

C typedefs become Z typedefs (`typedef c::FILE FILE;`), and globals become `extern` declarations.
C's built-in Boolean type (`_Bool` or C23 `bool`) is emitted as Z `bool`.
Variadic functions such as `printf` are wrapped by forwarding to their `v*` variants (`vprintf`). The
standard library's `z::cstdio`, `z::cstdlib`, `z::cstring` and `z::cctype` are generated this
way (see [Standard Library](./stdlib.md)).

Set `import_macros = true` to export active, nonempty object-like and function-like
macros from the headers as [`#Xdefine` aliases](./macros.md#exported-macros-xdefine).
For example, with `headers = stdio.h`, a binding imported as `stdio` exposes
`stdio::EOF`. `allow` and `deny` filter macro names too. Predefined macros, command-line
defines, and macros from compiler preincludes aren't exported. Internal names such
as `__name` are skipped unless named in `allow`. The aliases use the same C macro support
and limitations as `c::NAME`; the headers must see the same preprocessor settings when compiled.
When a macro names a function-pointer variable, as in GLAD's `#define glClear glad_glClear`,
the generated alias gets a comment with the pointer type's signature, such as
`// void clear(GLbitfield mask)`, which the language server shows on hover.

### Filtering and renaming

`allow` and `deny` take comma-separated entries matched against the raw C name. An entry that is a
plain identifier (`sqrt`) must match exactly. Anything else is a [regex](./stdlib.md#zregex--regular-expressions) that may
match anywhere in the name (`^glfw`, `_l$`). Commas inside `()`, `[]` or `{}` don't split entries,
and `\,` is a literal comma. Both keys, and `rename`, can be repeated; the lines accumulate. `deny`
wins over `allow`. Because `;` and `#` start a comment in config values, a pattern can't contain
them.

Generated Z names can drop C prefixes:

```ini
[bindgen]
module = glfw
headers = GLFW/glfw3.h
allow = ^glfw, ^GLFW
strip_fn_prefix = glfw         ; glfwWindowHint -> windowHint (first char lowercased)
strip_type_prefix = GLFW       ; GLFWwindow -> Window (first char uppercased)
strip_macro_prefix = GLFW_     ; GLFW_OPENGL_CORE_PROFILE -> OPENGL_CORE_PROFILE
; strip_prefix = foo_          ; fallback for every kind, case unchanged
rename = ^gl([A-Z]) -> \l$1    ; regex escape hatch, tried before the strip rules
```

Each strip key takes a comma-separated list, and the first matching prefix is used. `rename =
PATTERN -> REPLACEMENT` replaces the first match. The replacement supports `$1`, `${name}` and `$$`.
A leading `\l` or `\u` lowercases or uppercases the next character. The first matching rule wins.
Renames apply to functions, structs, typedefs and macros. Globals keep their `c::` names.

If a renamed result isn't a usable identifier, the C name is kept instead. That covers an empty
result, a leading digit (`GL_2D` stays `GL_2D`), and a C or Z keyword (`libDefault` stays
`libDefault`, not `default`). It also covers two symbols renamed to the same name: symbols keeping
their C name take priority, and later collisions also keep theirs.

Types that an emitted function, global or typedef uses are pulled in even when `allow` doesn't match
them (unless `deny` does). They're emitted under their Z names: `GLFWwindow *` in a signature
becomes `Window *`. Lowercase C typedefs such as `uint32_t` or `size_t` are never re-exported, so
they stay `c::uint32_t`. Function-pointer typedefs stay `c::` names as well.

Set `import_docs = true` to copy leading `/** ... */`, `/*! ... */`, `///`, and `//!` comments
from active C function declarations onto their generated wrappers. The language server reads these
comments from the generated module after the project is built. Plain C comments, macros, and
declarations without a generated wrapper are not imported as documentation.

**Standalone**, `zc bindgen path/config.zgen` writes `output`, or by default `path/config.z`
(for a config under a `src/` directory: `<project>/build/_gen/<rel>.z`). `--stdout` prints the
result instead.

## Name mangling

Every non-`c::` function and global gets a mangled symbol that encodes its namespace, name and
parameter types. For example, `int area(int, int)` in `demo::geom` becomes
`_ZN4demo4geom_F4areaiPiiE`. Use `zc demangle <sym>` and `zc mangle <ns::name>` to convert by hand.
The full scheme is documented in [ABI](./abi.md).
