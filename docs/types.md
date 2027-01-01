# Types

Z uses C's type system. It adds built-in `bool` and `null`, the `result<T>` and `option<T>`
sum types, and generic structs.

## Built-in types

- All C arithmetic types: `char`, `short`, `int`, `long`, `long long` (with `signed`/`unsigned`),
  `float`, `double`, and `void`.
- `bool`, `true` and `false` work without including `<stdbool.h>`.
- `null` is the null pointer. It lowers to `((void*)0)`.
- `str` is the built-in string view, `const char[:]`, with methods (see [`str`](#str)).
- `size_t`, `int8_t` … `int64_t`, `uint8_t` … `uint64_t` and the other `<stddef.h>`/`<stdint.h>`/
  `<sys/types.h>` types are always available, because those headers are included automatically.

## Structs, unions, enums, typedefs

```c
import z::io;

struct Vec2 { float x; float y; };

union Number { int i; float f; };

enum Color { RED, GREEN = 5, BLUE };

typedef unsigned long Count;
typedef struct Node { int value; struct Node *next; } Node;

int c::main() {
    Vec2 v = { 1.0f, 2.0f };          // `struct` keyword optional
    union Number n;
    n.i = 7;
    Color c = Color::BLUE;
    Count total = 3;
    Node second = { 2, null };
    Node first = { 1, &second };
    int grid[2][3] = { { 1, 2, 3 }, { 4, 5, 6 } };
    int8_t small = -5;
    uint64_t wide = 1;
    size_t bytes = sizeof(Vec2);

    io::printf("%.1f %d %d %lu %d %d %d %ld %zu\n", (double)v.y, n.i, (int)c, total,
               first.next->value, grid[1][2], small, (long)wide, bytes);
    return 0;
}
```

Notes:

- Structs and enums can be named without the keyword (`Vec2 v;`, `Color c;`).
  Unions keep their keyword (`union Number`).
- Structs and typedefs are exported. An importer refers to them through the module qualifier, e.g.
  `shapes::Circle c;` or `shapes::Real r;`.
- Z does not declare unscoped enums. Qualify variants by their type, even across imports:
  `colors::Color c = colors::Color::RED;`. Cast explicitly when passing an enum as an integer.
- Anonymous typedef structs (`typedef struct { ... } T;`) work; the compiler gives the struct a
  hidden tag.
- Exported function signatures may use typedef names (`Circle make_circle(Real r)`); importers
  receive the typedefs together with the function.
- C types from headers are written `c::name` (`c::FILE *`). C's tagged types are
  `c::struct_tm`, `c::union_x` and `c::enum_x` (for `struct tm`, …). See [C Interop](./c-interop.md).

## Field tags

A struct or union member may end with a backtick-quoted *tag*, which is metadata available at
run time through [`z::reflect`](./variadics.md#field-tags). Tags follow Go's convention of
space-separated `key:"value"` pairs, which the [serialization](./serialization.md) modules use:

```c
struct User {
    int id        `json:"id" yaml:"ident"`;
    char *name    `json:"name"`;
    char *token   `json:"-"`;                 // never serialized
    char *email   `json:"email,omitempty"`;   // skipped when null/zero
    unsigned flags : 4 `json:"flags"`;        // after a bitfield width
};
```

The text between the backticks is taken literally, without escapes, and must fit on one line.
Backtick strings are only valid as field tags. Tags are exported with the struct, so imported
types keep them.

## Scoped enums

`enum` declares a scoped, strongly typed enumeration. Variants are named through the
type (`Color::Red`), never injected into the enclosing scope, and do not convert implicitly to or
from integers:

```c
enum Color { Red, Green = 5, Blue };
enum Small : unsigned char { A, B };         // optional integer base

Color c = Color::Green;
int n = (int)c;                 // explicit casts in both directions
Color d = (Color)6;             // Blue
c.name();                       // "Green"; null for a value that is not a variant
switch (c) { case Color::Red: ...; case Color::Blue: ...; }
```

- Allowed: assignment, `==`/`!=`/`<`/… between values of the **same** enum type, `switch`
  (case labels must be variants of that enum), casts, `sizeof` (the size of the base type).
- Rejected with a diagnostic: arithmetic, `!`/`~`/`-`, `++`/`--`, use as a condition, indexing,
  mixing with integers or with another enum type.
- `.name()` returns the variant name as a `const char*`. `io::println("{}", c)` prints the
  variant name too, including inside structs.
- Exported Z enums are used as `mod::Color` and `mod::Color::Red`; values, mangling and
  `.name()` work across modules. The ABI representation is the base integer type.
- `enum class` without data has the same behavior. With data it is a
  [tagged union](#enums-with-data).
- Enums imported from C headers keep their C behavior.

## Enums with data

An `enum class` variant may carry fields, as in Rust. Each variant is created with
`Type::Variant(...)`. A variant without fields can also be named as a value:

```c
enum class Shape {
    Circle(double r),
    Rect(double w, double h),
    Label(const char *text, int),   // unnamed fields are `_0`, `_1`, ...
    Empty,
};

Shape a = Shape::Circle(2.0);
Shape b = Shape::Rect(3, 4);
Shape e = Shape::Empty;             // same as Shape::Empty()
```

To read the fields, `switch` on the value. Each `case` names the variant and binds its fields
in order:

```c
double area(Shape s) {
    switch (s) {
    case Shape::Circle(r):    return 3.14159 * r * r;
    case Shape::Rect(w, h):   return w * h;
    case Shape::Label(_, n):  return n;        // `_` ignores a field
    case Shape::Empty:        return 0;
    }
    return 0;
}
```

- Bindings are copies of the fields. They are scoped to their `case`, up to the next label, so
  different cases may reuse the same names. A case may declare variables directly after its label.
- `case Shape::Rect:` with no parentheses matches the variant and ignores its fields.
- The switch must handle every variant, unless it has a `default:` label.
- A case that binds fields cannot share its body with other labels, as in
  `case A(x): case B: ...`.
- Variants with data need `enum class` and a file-scope declaration. A plain `enum` stays a
  scoped C-style enum.
- An optional base type (`enum class Token : unsigned char { ... }`) sets the type of the tag.
- The type is an ordinary struct. Values can be copied, passed and returned, and the type can be
  exported from modules. It stores a tag `__tag` followed by a union `__data` holding one
  struct per variant with data. These implementation names are not a stable API.

## Tuples

A tuple type lists its element types in parentheses. Elements are accessed with `.0`, `.1`, ...;
a function returns several values by returning a tuple.

```c
(int, int) divmod(int a, int b) { return (a / b, a % b); }

int c::main() {
    auto (q, r) = divmod(17, 5);     // destructure: q = 3, r = 2
    auto (_, rem) = divmod(9, 4);    // `_` skips an element
    (int, char *) t = (1, "one");
    t.0 = 2;
    ((int, int), char) n = ((1, 2), 'x');
    int b = n.0.1;                   // nested access
    io::println("{}", t);       // (2, "one")
    return 0;
}
```

- `(a, b)` is a tuple literal where a tuple is expected (a return, an initializer, an argument,
  an `auto` initializer or a typed variadic argument). Elsewhere it is still the C comma
  operator, so `x = (f(), 1);` and C variadic calls keep their meaning.
- Tuple types are structural: `(int, char *)` is the same type in every module. The layout is a
  C struct with fields in order, so tuples can be passed and returned by value on both backends.
  The mangled name is `W<element codes>E` (see [ABI](./abi.md)).
- Elements cannot be `void`, arrays, functions or incomplete types.
- `auto (a, b) = expr;` requires `expr` to be a tuple with exactly as many elements as names.
- Reflection prints tuples as `(1, "x")`; their `TypeInfo` has the `Z_FLAG_TUPLE` flag.

## Slices

`T[:]` is a slice: a pointer to `T` plus a length, laid out as `struct { T *ptr; size_t len; }`.
It is written like an array declarator (`int xs[:]`) or as part of the type (`int[:] f()`).

```c
long total(const int xs[:]) {
    long t = 0;
    for (c::size_t i = 0; i < xs.len; i++) t += xs[i];
    return t;
}

int[:] tail(int xs[:]) { return xs[1:]; }

int c::main() {
    int data[5] = {1, 2, 3, 4, 5};
    total(data);                  // an array converts to a slice of all its elements
    int mid[:] = data[1:4];       // 2, 3, 4
    int *p = data;
    int first[:] = p[0:2];        // a pointer needs both bounds
    const char s[:] = "hi";       // string literals exclude the terminator: s.len == 2
    io::println("{}", mid);  // [2, 3, 4]
    return 0;
}
```

- `s.ptr` and `s.len` are the fields; `s[i]` indexes the elements (unchecked, like a pointer).
- `x[lo:hi]` slices an array, a pointer or a slice. `lo` defaults to 0 and `hi` to the length; a
  pointer has no length, so `hi` is required. Constant bounds are checked against array sizes.
- A sized array converts implicitly to a slice, and `T[:]` converts to `const T[:]`. A pointer does
  not convert; slice it with explicit bounds.
- Globals can be initialized from a global array with constant bounds (`int g[:] = arr[1:3];`).
- The element type cannot be `void`, a function or an incomplete type. Slices of slices work.
- The mangled code is `L<element>` (see [ABI](./abi.md)). Reflection prints slices like arrays (and
  `char` slices as strings); `reflect::elem` and `reflect::slice_len` read their elements.

### `str`

`str` is a built-in name for `const char[:]`: a read-only view of text that someone else owns. It
is the type to use for text parameters. It needs no import, and it has the same layout, mangling
and ABI as `const char[:]`.

```c
str name = "world";              // no allocation; name.len == 5 (no NUL)
const char *p = getenv("HOME");
str home = p;                    // the text up to the NUL (null is empty)
char buf[32] = "abc";
str b = buf;                     // up to the first NUL in the array
```

C text converts to `str` implicitly:

- A string literal converts at compile time; its length leaves out the NUL. The literal itself is
  still a `char[N]`, so passing it to a C function works as before.
- A `char *` or `const char *` converts by scanning for the NUL (`strlen`). Null gives an empty
  `str`.
- A `char` array converts up to its first NUL (or its size).
- `string::String` converts implicitly too (see [`z::string`](./stdlib.md#zstring--strings)).

A `str` does **not** convert to `const char *`, because it need not be NUL-terminated (`s[1:3]`
is not). Use one of these instead:

- `s.copy_to(buf, sizeof(buf))` copies into a buffer and adds the NUL;
- `string::to_cstr(s)` returns a heap copy;
- `s.ptr` works when you know the text is terminated.

`a == b` and `a != b` compare the text when either side is a `str`. The other side can be anything
that converts to `str`. They never compare pointers.

Built-in methods (no import):

| Method | Description |
|---|---|
| `is_empty()`, `at(i)` (0 when out of range) | access |
| `slice(start, end)` | `s[start:end]`, clamped to the length |
| `eq(other)`, `cmp(other)` (-1/0/1, bytewise) | compare |
| `starts_with(p)`, `ends_with(p)`, `contains(n)`, `count(n)` | test |
| `find(n)`, `find_from(n, from)`, `rfind(n)`, `find_char(c)`, `rfind_char(c)` | index or -1 |
| `trim()`, `trim_start()`, `trim_end()`, `strip_prefix(p)`, `strip_suffix(p)` | narrower views |
| `split_once(sep, &before, &after)` | split at the first `sep`; false if absent |
| `parse_long(&out)` | decimal with an optional sign; false on bad input or overflow |
| `hash()` | FNV-1a |
| `copy_to(buf, cap)` | copy into `buf` with a NUL (truncated to `cap - 1`); returns `buf` |

```c
str line = "  name = Ada  ";
str key, value;
if (line.trim().split_once(" = ", &key, &value) && key == "name") {
    char out[16];
    puts(value.copy_to(out, sizeof(out)));   // Ada
}
```

Each module gets its own private copy of the methods it calls. They are compiled from Z source
built into the compiler.

Pointers, arrays, function pointers, `const`/`volatile`, bit-fields and the other C declarator
forms work as in C. For function pointers, see the caveat in [Functions](./functions.md#function-pointers).

## Arrays

An array size can also be written on the type, before the name. `T[N] x` means the same as `T x[N]`:

```z
float[] vertices = {-0.5f, -0.5f, 0.0f};  // same as float vertices[] = {...}
int[2][3] grid;                           // same as int grid[2][3]
void draw(float[] values, int n);         // a parameter: decays to float * as usual
```

- Every declarator in a declaration gets the prefix array type: `int[] a = {1}, b = {1, 2};`
  declares two arrays, with sizes 1 and 2.
- Prefix and declarator suffixes combine. The prefix applies to the element type, so
  `int[2] c[4]` is `int c[4][2]` and `int[3] *row` is a pointer to `int[3]`.
- The prefix form works anywhere a declaration does: globals, locals, parameters, struct fields
  and typedefs. `T[:]` is a [slice](#slices), not an array.

## Result and option types

| Type | Layout (C equivalent) | Constructors |
|---|---|---|
| `result<T>` | `struct { int error; const char *errmsg; T val; }` | `return ok(v);`, `return err("msg");` |
| `option<T>` | `struct { int has; T val; }` | `return some(v);`, `return none;` |

```c
result<int> parse_digit(char ch) {
    if (ch < '0' || ch > '9') return err("not a digit");
    return ok(ch - '0');
}
```

Usage patterns, `.unwrap()`, `unwrap_or` and the remaining details are covered in
[Error Handling](./error-handling.md).

## Generics

A `generic<...> { ... }` block is a template. Its structs, functions and methods are written
once, then checked and compiled for each set of type arguments the program uses (`Box<int>`,
`max<long>`). Unlike textual expansion, every instance is type-checked from the template's own
syntax tree, so errors point into the template source with a note saying which use requested it.

```c
generic<T> {
    struct Box { T value; };
    static Box Box::new(T v) { Box b = { v }; return b; }   // a static function: no `self`
    T Box::get() { return self->value; }
    void Box::set(T v) { self->value = v; }
}

generic<A, B> {
    struct Pair { A first; B second; };
    Pair make_pair(A a, B b) { Pair p; p.first = a; p.second = b; return p; }
}

generic<T: integer> {
    T max(T a, T b) { return a > b ? a : b; }
}

int c::main() {
    Box<int> b = Box<int>::new(0);   // type arguments go before `::`
    b.set(41);
    Pair<int, char *> p = make_pair(7, "seven");   // A and B inferred from the arguments
    long m = max<long>(5, 2);                      // or written explicitly
    int (*f)(int, int) = max<int>;                 // a specific instance as a value
    return b.get() + 1 + p.first + (int)m + f(1, 2);
}
```

Inside the block, the struct is named without arguments (`Box`, `Pair`), and every
declaration may use the type parameters. A name of the block used inside it means the instance
with the same arguments (`spawn` inside `generic<L>` is `spawn<L>`); to call a sibling with other
arguments, put it in its own block. A generic exported by a library is instantiated in the module
that uses it, so its body can only use the library's public names, not `static` ones. A block may contain structs, functions, methods,
typedefs and nested `generic` blocks; unions work like structs (`Slot<T>`). Variables and enums are not allowed.

### Type inference

When a generic function is called without `<...>`, each type parameter is inferred from the
arguments. Parameters written as `T`, `T *`, `T[]`, `T[:]` or `Box<T>` are matched against the
argument types, after arrays decay to pointers (an array passed for a `T[:]` parameter gives its
element type). A parameter can also take a closure's own type, so `L less` in
`void sort_by(T[:] xs, L less)` calls the closure directly instead of through a `fn` value. A parameter that no argument determines, or one
that two arguments disagree on, is an error that suggests writing the arguments:

```text
error: conflicting types for type parameter `T` of `max`
  --> src/main.z:10:12
   |
10 |     max(1, 2L);
   |            ^^ this argument makes `T` `long`
   |
   = note: earlier arguments make `T` `int`
   = help: choose the type explicitly, such as `max<int>(...)`, or convert the argument
```

### Constraints and interfaces

A parameter can be constrained with `T: kind`, and several constraints are joined with `+`
(`T: integer + Hashable`). The built-in kinds are:

| Kind | Accepts |
| --- | --- |
| `any` | every type (the default) |
| `integer`, `signed`, `unsigned` | integer types, including `char`, `bool` and enums |
| `float` | `float`, `double`, `long double` |
| `numeric` | integer or floating types |
| `scalar` | numeric types and pointers |
| `pointer` | pointer types |
| `record` | structs and unions |

An `interface` names methods that a struct must have. `Self` stands for the type being checked:

```c
interface Show {
    void show();
}

struct Pt { int x; int y; };
void Pt::show() { io::printf("(%d,%d)\n", self->x, self->y); }

generic<T: Show> {
    void show_twice(T *v) { v->show(); v->show(); }
}
```

Constraints are checked when the instance is requested, before its body is, so a mismatch is
reported at the use with a note pointing at the constraint (and at the missing interface method):

```text
error: the type `double` does not satisfy `T: integer`
 --> src/main.z:9:5
  |
9 |     max(1.5, 2.0);
  |     ^^^ required by `max<double>`
  |
  = help: `integer` accepts integer types (`char`, `int`, `long`, `size_t`, enums...)
note: the constraint is declared here
```

### Generic methods

A `generic` block nested inside another declares methods with their own type parameters. They
are called with explicit or inferred arguments:

```c
generic<T> {
    struct Stack { T *items; int len; };
    generic<U> {
        U Stack::fold(U init, U (*f)(U, T)) {
            U acc = init;
            for (int i = 0; i < self->len; i++) acc = f(acc, self->items[i]);
            return acc;
        }
    }
}

long total = s.fold<long>(0, add);
```

An ordinary (non-generic) struct gets generic methods from a top-level block that names it as
the owner. They are exported like other generic blocks, so a library can add them to its own
structs:

```c
struct Arena { char *base; size_t used; size_t cap; };

generic<T> {
    T *Arena::make() {
        T *p = (T *)(self->base + self->used);   // (alignment omitted)
        self->used += sizeof(T);
        return p;
    }
}

Point *p = arena.make<Point>();
```

### Instantiation and modules

- Instances are created on first use. Method and function bodies are checked and emitted only
  if they are used, so a template may contain methods that make sense only for some arguments.
- Type arguments can be any type, including other instances (`Box<Box<char *>>`), pointers,
  slices and tuples.
- Generic blocks are exported through the module's `.sym` file. Importers use them qualified
  (`coll::Stack<int>`, `coll::clamp(15, 0, 10)`) and compile the instances they use. An
  instance passed between modules (`coll::Stack<int> coll::range(int)`) is the same type in
  both modules.
- Reflection spells instances with their arguments: `app::Box<int>`.

### Example: `z::vec`

The standard library's `vec::Vec<T>` is a `generic<T>` block. Its method bodies call
`z::realloc` and `z::free`; they are instantiated in *your* module without you importing `z`:

```c
import z::io;
import z::vec;

int c::main() {
    vec::Vec<int> v = vec::Vec<int>::new();
    v.push(10);
    v.push(20);
    for (size_t i = 0; i < v.length; i++) io::println("{}", v.get(i));
    v.free();
    return 0;
}
```
