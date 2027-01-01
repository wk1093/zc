# Macros and Preprocessing

Z source goes through the C preprocessor, so ordinary `#define`, `#if` and friends work.
Z adds one directive, `#Xdefine`, which exports a macro to importers. Generic templates are a
language feature, not a macro: see [Types → Generics](./types.md#generics).

## Exported macros: `#Xdefine`

```c
// src/mathx.z
#Xdefine SQUARE(x) ((x) * (x))
#Xdefine MAX(a, b) \
    ((a) > (b) ? (a) : (b))
#Xdefine NAME_OF(x) #x
#Xdefine LIMIT() 100

int cube(int x) { return SQUARE(x) * x; }   // unqualified in the defining module
```

```c
// src/main.z
import z::io;
import mathx;
import mathx as m;

int c::main() {
    io::println("{}", mathx::SQUARE(4));        // 16
    io::println("{}", m::MAX(3, 9));            // 9: the alias works too
    io::println("{}", mathx::LIMIT());          // 100
    const char *name = mathx::NAME_OF(hello);
    io::println("{}", name);                    // hello
    return 0;
}
```

- Importers call the macro through the module qualifier or alias (`mathx::SQUARE`, `m::MAX`).
  The defining module uses the bare name.
- Line continuations (`\`), stringizing (`#x`) and token pasting (`a##b`) work.
- Exported macros are recorded in the `.sym` file (`MACRO demo::mathx::SQUARE (x) ((x) * (x))`)
  and embedded in library archives.
- Object-like macros are exported too: `#Xdefine LIMIT 100` is recorded as
  `MACRO demo::mathx::LIMIT = 100` and importers write `mathx::LIMIT`.
- Variadic macros work, both locally and across modules:

  ```c
  #Xdefine LOG(fmt, ...)   io::printf("[log] " fmt "\n", __VA_ARGS__)
  #Xdefine LOG0(fmt, ...)  io::printf(fmt "\n" __VA_OPT__(,) __VA_ARGS__)  // C23 __VA_OPT__
  #Xdefine GLUE(fmt, ...)  io::printf(fmt "\n", ##__VA_ARGS__)             // GNU comma elision
  #Xdefine NAMED(args...)  io::printf(args)                                // GNU named variadic
  #Xdefine STR_ALL(...)    #__VA_ARGS__
  ```

  `mod::LOG0("hi")` and `mod::GLUE("hi")` expand without a trailing comma.
- A macro body expands at the call site, so names it uses must be visible there: an exported
  macro that calls a helper in its own module should write `mod::helper(...)`.

## Local macros: `#define`

`#define` behaves exactly as in C and is **not** exported. Conditional compilation, `#error`
and predefined macros come from the C preprocessor:

```c
#define LOCAL_TWICE(x) ((x) * 2)

#if defined(__linux__)
#define PLATFORM "linux"
#else
#define PLATFORM "other"
#endif
```

Macros defined with `-D` in the project's `cflags` (e.g. `cflags = -DFACTOR=3`) are visible to Z
code too. Macros can also generate functions; `z::io` uses one to define its `print`/`println`
overloads.

## Headers: `cdep`

`cdep` adds a C header to the generated code. A plain `#include` also works but applies only to
the current file; `cdep` can be exported to importers.

```c
cdep "stdio.h";          // this file only
export cdep "math.h";    // this file and every module that imports it
```

`cdep` reads a C header (like `#include`), and its declarations become available
under `c::` (`c::printf`, `c::sqrt`). See [C Interop](./c-interop.md).
