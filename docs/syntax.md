# Syntax

Z is a superset of C: function bodies, statements, expressions, declarations and the
preprocessor are C (C99/C11 style). Z adds a module system, name mangling, overloading, methods,
`result`/`option` types and a few macro directives. This page lists what is the same and what is new.

## Unchanged from C

Everything in this example is plain C and compiles as-is:

```c
import z::io;

struct Point { int x; int y; };

enum Dir { NORTH, EAST, SOUTH, WEST };

static int table[] = { 1, 2, 3, 4 };

/* block comment */
static const char *dir_name(Dir d) {
    switch (d) {
    case Dir::NORTH: return "north";
    case Dir::EAST:  return "east";
    default:    return "other";
    }
}

int c::main() {
    // literals
    int hex = 0xFF;
    int bin = 0b1010;
    unsigned long big = 10000000000UL;
    double ratio = 1.5e3;
    float half = 0.5f;
    char letter = 'z';
    const char *msg = "multi-part "
                      "string";
    bool flag = true;
    void *nothing = null;

    Point p = { .x = 1, .y = 2 };
    Point *pp = &p;
    pp->y += 10;
    struct Point q = (Point){ 3, 4 };

    int sum = 0;
    for (int i = 0; i < (int)(sizeof(table) / sizeof(table[0])); i++) sum += table[i];
    int n = 0;
    do { n++; } while (n < 3);
    while (1) { if (n-- == 0) break; }
    if (flag && nothing == null) goto done;
    io::println("skipped");
done:
    io::printf("%d %d %lu %.1f %.1f %c %s\n", hex, bin, big, ratio, (double)half, letter, msg);
    io::printf("%d %d %d %d %s\n", p.x, p.y, q.x, sum, dir_name(Dir::EAST));
    return 0;
}
```

The following are all the same as in C:

- **Comments:** `// line` and `/* block */`.
- **Literals:** decimal, hex (`0xFF`), binary (`0b1010`), octal, integer suffixes (`U`, `L`, `UL`, …),
  floats (`1.5e3`, `0.5f`), character literals, string literals with adjacent-literal
  concatenation and escapes.
- **Statements:** `if`/`else`, `for`, `while`, `do`/`while`, `switch`/`case`/`default` (including
  GNU case ranges, `case 'a' ... 'z':`), `break`, `continue`, `return`, `goto` and labels, plus GNU [computed `goto`](#computed-goto).
- **Expressions:** all C operators, including casts, `sizeof`, ternary, compound assignment,
  designated initializers and compound literals. GNU statement expressions (`({ int t = f(); t * 2; })`)
  also work.
- **Declarations:** `struct`, `union`, `enum`, `typedef`, `static`, `extern`, `const`, `volatile`,
  arrays and pointers (array sizes can also go on the type: `float[] v = {...}` is `float v[] = {...}`,
  see [Arrays](./types.md#arrays)), including variable length arrays (`int buf[n];`, VLA parameters such as
  `int m[rows][cols]`, and typedefs of VLA types). `sizeof` of a VLA is computed at run time, and
  its storage is released when the block that declared it exits (with the `c` backend and a C
  compiler other than GCC: when the function returns). Jumping into the scope of a VLA with
  `case` or `goto` is an error.
- **Preprocessor:** `#define`, `#if`/`#ifdef`, `#error`, … go through the C preprocessor
  (see [Macros](./macros.md)).

## Differences from C

| Feature | Z | Notes |
|---|---|---|
| Module declaration | `ns geom;` | [Modules](./modules.md) |
| Imports | `import z::io;`, `import z::string as s;`, `import m as ::;` | [Modules](./modules.md) |
| Qualified names | `io::println("{}", x)`, `shapes::Circle` | `::` separates namespace components |
| C names | `c::printf`, `int c::main()` | `c::` means "unmangled C symbol" ([C Interop](./c-interop.md)) |
| Headers | `cdep "stdio.h";`, `export cdep "x.h";` | Use these instead of `#include` |
| Struct types | `Point p;` | The `struct` keyword is optional when naming a struct type. `struct Point p;` also works. |
| `bool`, `true`, `false` | built in | No `<stdbool.h>` needed |
| `null` | built in | Lowers to `((void*)0)` |
| Overloading | `int f(int)` and `int f(double)` | [Functions](./functions.md#overloading) |
| Operator overloading | `V2 operator+(V2 a, V2 b)` (needs `operators = true` to define) | [Functions](./functions.md#operator-overloading) |
| Implicit conversion | `implicit Meters meters(double v)` (needs `implicit_casts = true` to define) | [Functions](./functions.md#implicit-conversions) |
| Methods | `int Counter::get() { return self->n; }` | [Functions](./functions.md#methods) |
| Static functions | `static Point Point::new(int x, int y)`, `Vec<int>::new()` | No `self`; the convention for constructors ([Functions](./functions.md#static-functions)) |
| `result<T>`, `option<T>` | `return ok(v);`, `return err("msg");`, `return some(v);`, `return none;` | [Error Handling](./error-handling.md) |
| `for`-`in` loops | `for (int x in xs)`, `for (auto (i, x) : enumerate(xs))` | [`for`-`in`](#for-in-loops) |
| Closures | `auto add = fn(int x) { return x + k; };` | [Functions](./functions.md#closures) |
| `fn` types | `void each(int[:] xs, fn<void(int)> f)` | [Functions](./functions.md#the-fn-type) |
| Generics | `generic<T> { struct Box { T v; }; }`, `Box<int>`, `max<long>(a, b)` | [Types](./types.md#generics) |
| Interfaces | `interface Show { void show(); }`, `generic<T: Show>` | [Types](./types.md#constraints-and-interfaces) |
| Exported macros | `#Xdefine NAME(a) ...` | [Macros](./macros.md) |
| Globals and functions | mangled per namespace, exported unless `static` | [ABI](./abi.md) |

Additional keywords: `ns`, `import`, `cdep`, `export` (before `cdep`), `as` (in imports),
`using`/`namespace` (see [Modules](./modules.md#using-namespace)), and `test` at file scope
(see [Testing](./testing.md)).
Inside function bodies, `self`, `ok`, `err`, `some`, `none`, `unwrap_or` and `.unwrap()` on results have special meaning
where described in their sections.

## `defer`

`defer STATEMENT;` or `defer { ... }` runs the statement when the enclosing block exits — by
falling off the end, `return`, `break`, `continue` or the end of a statement expression. Deferred
statements run in reverse order. The return value is computed before deferred code runs, and
`return`/`break`/`continue`/`goto` are not allowed inside a `defer`.

```c
int copy(const char *path) {
    c::FILE *f = c::fopen(path, "r");
    if (!f) return -1;
    defer c::fclose(f);
    char *buf = z::malloc(4096);
    defer z::free(buf);
    // ... every return below closes `f` and frees `buf`
    return 0;
}
```

## `auto`

`auto NAME = EXPR;` declares a local variable whose type is the type of `EXPR`, with top-level
qualifiers dropped (`const auto n = f();` adds them back). It needs an initializer that is an
expression, not a `{...}` list. `auto (a, b) = EXPR;` destructures a tuple; see
[Tuples](./types.md#tuples). Outside these forms `auto` is still accepted as the C storage class.

## `for`-`in` loops

`for (DECL in SEQ) BODY` runs `BODY` once per element of `SEQ`. `SEQ` can be:

- an array of known length (not a temporary)
- a slice (`T[:]`, `str`)
- a struct with an `iter()` method; the loop iterates over what `iter()` returns (`Vec<T>::iter()`
  returns a slice, `Map`/`StrMap` return iterators)
- an iterator: a struct whose `next()` method returns `option<T>`, `some(x)` per element, then `none`

```c
int xs[4] = {3, 1, 4, 1};
int total = 0;
for (int x in xs) total += x;            // by value
for (int *p in xs) *p *= 2;              // by pointer: modifies the array
for (auto (i, x) : enumerate(xs)) io::println("xs[{}] = {}", i, x);

vec::Vec<int> v = vec::Vec<int>::new();
for (auto x in v) io::println("{}", x);

map::Map<int, int> m = {};
for (auto (key, val) in m) *val += key;  // map iterators yield `(K, V *)`
```

The element binding can be a value (`int x`, `auto x`), a pointer to the element (`int *p`, only for
arrays, slices and things whose `iter()` returns one), or a tuple pattern `auto (a, b)` when the
elements are tuples. `SEQ` is evaluated once. `break` and `continue` work as in `for`.

To get the index as well, write the loop with `:` and `enumerate(SEQ)`:
`for (auto (i, x) : enumerate(SEQ))`. It iterates the same way and adds a `size_t` index in front
of the element; for tuple elements the pattern is `auto (i, k, v)`, and `auto (i, *p)` binds
the element's address. `enumerate` must be used with `:`, and `:` only with `enumerate`.

The loop lowers to the plain indexed loop (or `while` over `next()`) you would write by hand, so
it optimizes to the same code. `enumerate` is part of the loop syntax, not a function: it allocates
nothing and is only recognized directly after the `:`.

## Computed `goto`

The GNU extension works: `&&label` is the address of a label in the current function (type
`void *`), and `goto *expr;` jumps to one. It is the usual way to write fast interpreters:

```c
int run(const unsigned char *code) {
    static const void *ops[] = { &&op_halt, &&op_inc, &&op_dec };
    int acc = 0;
    goto *ops[*code++];
op_inc:
    acc++;
    goto *ops[*code++];
op_dec:
    acc--;
    goto *ops[*code++];
op_halt:
    return acc;
}
```

Label addresses can be stored in variables and static tables, compared, and subtracted
(`&&b - &&a` is a constant). They are opaque tokens rather than machine addresses, so both
backends produce the same behavior. Jumping to an address taken in another function is
undefined behavior. A label whose address is taken must exist (`use of undeclared label`), the
target of `goto *` must be a pointer, and the usual `goto` rules apply: no jumping into the scope
of a variable length array, and no `goto` in a function that uses `defer`.

## Atomics

The GCC/Clang atomic builtins are part of the language, with the same signatures as in C:

- The `__atomic_*_n` forms: `load_n`, `store_n`, `exchange_n` and `compare_exchange_n`.
- `__atomic_fetch_OP` and `__atomic_OP_fetch`, for `add`, `sub`, `and`, `or`, `xor` and `nand`.
- `__atomic_test_and_set`, `__atomic_clear`, `__atomic_thread_fence`, `__atomic_signal_fence`,
  `__atomic_always_lock_free` and `__atomic_is_lock_free`.
- The legacy `__sync_*` family.
- The `__ATOMIC_RELAXED` .. `__ATOMIC_SEQ_CST` constants.

```c
long hits;
__atomic_fetch_add(&hits, 1, __ATOMIC_RELAXED);
int expected = 0;
bool won = __atomic_compare_exchange_n(&state, &expected, 1, false, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE);
```

How the backends and checker handle them:

- **Lowering:** the `llvm` backend emits native `atomicrmw`, `cmpxchg`, atomic loads and stores,
  and `fence`. The `c` backend emits the GNU `__atomic_*` builtins.
- **Operands:** must be integers or pointers of 1, 2, 4 or 8 bytes. The arithmetic operations take
  integers only.
- **Orderings:** a non-constant ordering is treated as `__ATOMIC_SEQ_CST`.
- **Generic forms:** `__atomic_load`, `__atomic_store`, `__atomic_exchange` and
  `__atomic_compare_exchange` move values through pointers. They are not supported; use the `_n`
  forms instead.

For typed atomic variables, see [`z::atomic`](./stdlib.md#zatomic--atomic-values).

## Embedding files

`@embed_str("path")` and `@embed("path")` read a file at compile time and put its contents in the
program:

```z
static const char *vert_shader = @embed_str("shaders/vertex.glsl");
static const uint8_t[:] icon = @embed("icon.png");
```

- **`@embed_str`** is a string literal with the file's text. It can initialize a `char` array,
  decay to `const char *` or convert to `str`, like any literal. A file containing a NUL byte is an
  error; use `@embed` for binary data.
- **`@embed`** is a `const unsigned char[N]` array (`N` is the file size, with no terminator). It
  converts to `const uint8_t[:]` with `len == N`, can initialize an array
  (`const uint8_t raw[] = @embed("x.bin");`), and `sizeof(@embed("x.bin"))` is `N`.
- **Paths** must be string literals. A relative path is resolved against the directory of the
  source file containing the `@embed`, not the working directory.
- **Rebuilds:** embedded files are tracked like included headers, so editing one rebuilds the
  modules that embed it.
- Both work at file scope and in functions, on every backend.

## Not supported

These C constructs are rejected with an error at their location:

- inline assembly (`asm`/`__asm__`);
- `_Generic` selections (use [overloaded functions](./functions.md#overloading) or
  [generics](./types.md#generics) instead);
- the `_Atomic` qualifier (use the [atomic builtins](#atomics) or
  [`z::atomic`](./stdlib.md#zatomic--atomic-values));
- `_Complex` types (use [`z::complex`](./stdlib.md#zcomplex--complex-numbers)).

Inside C headers they are only an error where a macro or `static inline` function that uses
them is used from Z. The bodies of header `static inline` functions additionally cannot use
statement expressions, case ranges or variable length arrays, which do work in Z code. Every
feature works the same on the `llvm` and `c` backends.

## Entry point

The program entry point is the C `main` symbol, so it is declared with the `c::` prefix:

```c
int c::main() { return 0; }
```

or `int c::main(int argc, char **argv)`.
