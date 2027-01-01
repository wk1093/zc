# Functions

Functions are declared as in C. Each non-`static` function is mangled with its module namespace
and parameter types (see [ABI](./abi.md)), which is what makes overloading possible.

```c
import z::io;

int later(int x);                       // prototype

int describe(int x) { return later(x) + 1; }
int later(int x) { return x * 10; }

int c::main() {
    io::println("{}", describe(4));           // 41
    return 0;
}
```

- As in C, a function must be declared (or prototyped) before it is called in the same file.
- `static` functions are private to the file. Other functions are exported and callable from
  importers as `module::name(...)` (see [Modules](./modules.md)).
- `c::name` defines or calls an **unmangled** C function (see [C Interop](./c-interop.md)).
  The entry point is `int c::main()`.
- To return several values, return a [tuple](./types.md#tuples):
  `(int, int) divmod(int a, int b) { return (a / b, a % b); }` and `auto (q, r) = divmod(7, 2);`.

## Overloading

Functions in a module may share a name if their parameter lists differ:

```c
const char *kind(int x) { return "int"; }
const char *kind(double x) { return "double"; }
const char *kind(const char *x) { return "string"; }

// kind(1) -> "int", kind(2.5) -> "double", kind("s") -> "string"
```

### Resolution

At each call, the compiler considers the overloads with the right number of arguments and scores
each one: an exact type match scores highest, a compatible pointer conversion scores lower, and
non-variadic candidates are preferred. The highest score wins. On a tie, the overload declared first wins.

The compiler knows the static type of these argument expressions:

- variables, parameters and globals declared with a built-in or struct type;
- integer, floating-point, character and string literals (`2.0f` is `float`, `2.0` is `double`,
  `'a'` and suffixed integers such as `1L` count as `int`);
- function call results, struct field access (`p.x`, `p->x`), dereference and indexing.

Casts, arithmetic (using C's usual arithmetic conversions), comparisons, `&x`, `?:`, values whose
type is a typedef, and the fields of `result`/`option` values (`r.val`, `r.errmsg`) are typed too:

```c
void show(int v)          { io::printf("int %d\n", v); }
void show(double v)       { io::printf("double %f\n", v); }
void show(const char *v)  { io::printf("string %s\n", v); }

int r = 2;
show(r + 1.0);       // double 3.000000
show((char *)"hi");  // string hi
```

If the type of an argument still cannot be determined (for example, a macro expansion), every
overload scores the same and the **first-declared** overload is chosen, with the argument converted
implicitly. Assign the argument to a typed variable to pick a specific overload.

## Methods

A function named `Type::name` is a method of struct `Type`. It has an implicit `Type *self`
parameter:

```c
struct Counter { int n; };
void Counter::add(int by) { self->n += by; }
int Counter::get() { return self->n; }

int c::main() {
    Counter c = { 0 };
    c.add(5);            // passes &c
    Counter *p = &c;
    p.add(1);            // through a pointer, `.` ...
    p->add(1);           // ... or `->`
    Counter::add(&c, 5); // explicit call: self is the first argument
    io::println("{}", c.get());
    return 0;
}
```

- Methods can be overloaded like other functions.
- If a struct has a field and a method with the same name, `obj.name` refers to the field. A call
  `obj.name(...)` uses the field only when it can be called (a function pointer, `fn` value or
  closure); otherwise it calls the method, so `struct Mutex { pthread_mutex_t lock; }` can still
  have `void Mutex::lock()`.
- Methods are exported with the struct's module and called the same way on imported types
  (`methods::Counter c; c.add(1);`).
- Methods are also how [generic](./types.md#generics) structs get behaviour.

### Static functions

`static` on a `Type::name` function makes it a *static function* of the struct: it has no
`self` and is called through the type. This is the convention for constructors; Z has no
constructor syntax, so a type is created with `Type::new(...)`:

```c
struct Point { int x; int y; };
static Point Point::new(int x, int y) { Point p = { x, y }; return p; }
static Point Point::origin() { return Point::new(0, 0); }

Point p = Point::new(1, 2);
```

- Unlike a plain `static` function, a static function of a struct is **not** file-private: it is
  exported with the struct, like a method.
- For a [generic](./types.md#generics) struct, give the type arguments before `::`:
  `vec::Vec<int>::new()`. Inside the `generic` block the bare name refers to the current
  instance (`Vec::new()`).
- Calling one on a value (`p.origin()`) is an error; it is not a method.
- A static function can be taken as a function pointer: `Point (*f)() = Point::origin;`.

### Properties

`prop T Type::name { ... }` declares a *property*: a computed, read-only member. It is read like
a field, without parentheses, and its body runs on each read:

```c
struct Vec3 { float x; float y; float z; };
struct Vec2 { float x; float y; };

prop Vec2 Vec3::xy { return (Vec2){self->x, self->y}; }
prop float Vec3::sum { return self->x + self->y + self->z; }

Vec3 v = { 1, 2, 3 };
Vec2 a = v.xy;        // 1 2
float s = v.xy.x + v.sum;
```

- A property has no parameters, and its `self` is `const Type *`, so it cannot modify the
  value it reads. It also cannot use global variables or declare `static` locals, and on `self`
  (or any other `const` value) it can call only other properties, not methods.
- It can call functions and use its own locals, such as `c::sqrtf(...)` or a copy of `*self`.
- The result is a value: `v.xy = w` is an error, and `v.xy()` is an error too.
- It works on rvalues (`make().xy`), through pointers (`p->xy`), and on `const` values.
- A field with the same name wins, as with methods. A name cannot be both a property and a
  method of the same type.
- `prop` is a keyword only at the start of a top-level declaration that is followed by a type,
  so it can still be used as an ordinary name.
- [`z::linalg`](./stdlib.md#zlinalg--vectors-and-matrices) uses properties for its swizzles
  (`v.xy`, `v.zyx`).

## Operator overloading

Arithmetic, comparison, bitwise and index operators can be given a meaning for structs and
unions. An overload is a free function named `operator` followed by the operator:

```c
struct V2 { float x; float y; };

V2 operator+(V2 a, V2 b) { return (V2){a.x + b.x, a.y + b.y}; }
V2 operator*(V2 a, float s) { return (V2){a.x * s, a.y * s}; }
V2 operator*(float s, V2 a) { return a * s; }
V2 operator-(V2 a) { return (V2){-a.x, -a.y}; }
int operator==(V2 a, V2 b) { return a.x == b.x && a.y == b.y; }
float *operator[](V2 *v, int i) { return i == 0 ? &v->x : &v->y; }
void operator*=(V2 *a, float s) { a->x *= s; a->y *= s; }

V2 c = a + 2 * b;   // operator+(a, operator*(2, b))
c[1] = 9;           // *operator[](&c, 1) = 9
c *= 0.5f;
```

| Operators | Form |
|---|---|
| `+ - * / % << >> & \| ^ == != < <= > >=` | `R operator+(A a, B b)` |
| `- + ! ~` (unary) | `R operator-(A a)` |
| `+= -= *= /= %= &= \|= ^= <<= >>=` | `void operator+=(S *a, B b)`; the first parameter is a pointer to the struct |
| `[]` | `T *operator[](S *s, I i)` (the result is an lvalue) or `T operator[](S s, I i)` (a value) |

Rules:

- At least one parameter must be a struct or union (or, for compound assignment and `[]`, a
  pointer to one). Built-in types keep their built-in operators, so an overload can never change
  what `1 + 2` means. `&&`, `||`, `=`, `,`, `->`, `.`, `&` (address-of), unary `*` and `++`/`--`
  cannot be overloaded.
- Overloads must be free functions in a Z namespace (not methods or `c::` functions). They are
  exported like other functions and found through the namespaces of the operand types, so
  `import z::linalg;` is enough to write `a + b` for its vectors without `using`.
- The operands are matched like [overloaded calls](#resolution). If no overload fits, the error
  labels each operand with its type and lists the candidates for those structs.
- Fallbacks: `a != b` uses `!(a == b)` when there is no `operator!=`, and `a += b` uses
  `a = a + b` (with `a` evaluated once) when there is no `operator+=`.

### The `operators` project flag

*Defining* overloads is opt-in per project: set `operators = true` in the `[build]` section of
`project.zproj` (see [Build System](./build-system.md#build)). Without it, declaring an
`operator` function is an error. *Using* overloads is always allowed: a library such as
[`z::linalg`](./stdlib.md#zlinalg--vectors-and-matrices) enables the flag for itself, and every
project that imports it can write `m * v` without enabling anything.

```text
error: defining operator overloads is not enabled for this project
 --> ./src/main.z:3:4
  |
3 | V2 operator+(V2 a, V2 b) { return (V2){a.x + b.x, a.y + b.y}; }
  |    ^^^^^^^^^
  |
  = help: add `operators = true` to the `[build]` section of project.zproj
  = note: code in any project can use the operators a library defines
```

## Implicit conversions

A function declared `implicit` is also an *implicit conversion* from its parameter type to its
return type. Wherever a value of the return type is expected and a value of the parameter type is
given, the compiler calls the function for you. This applies to initializers, assignments,
arguments, `return` values and casts:

```c
struct Meters { double v; };

implicit Meters meters(double v) { Meters m = { v }; return m; }
implicit double meters_value(Meters m) { return m.v; }

double twice(double x) { return x * 2; }

Meters m = 1.5;            // meters(1.5)
double d = twice(m);       // twice(meters_value(m))
Meters n = (Meters)2.0;    // explicit casts use the same conversion
```

An `implicit` function is still an ordinary function and can be called by name. It can also be a
[static function](#static-functions) of a struct: `static implicit str String::as_str(String s)`.

Rules:

- It takes exactly one parameter and returns a value, and the parameter or the return type must
  be a struct or union. Conversions between built-in types follow C and cannot be extended, so an
  `implicit` function can never change what `int x = 2.5;` means.
- It cannot be a method (with `self`) or a `c::` function. It also cannot convert a type to a
  type it already converts to on its own.
- Only one conversion is applied per value; conversions do not chain.
- A pointer result may only gain qualifiers. A conversion that returns `const char *` is never
  used where a `char *` is expected; the error says so.
- Built-in conversions always win. In [overload resolution](#resolution), a candidate that needs an
  implicit conversion scores below every exact or pointer-compatible match, so `kind(int)` and
  `kind(Meters)` resolve `kind(3)` and `kind(m)` as expected.
- If two conversions fit, the use is an error that lists both. Call the one you want explicitly.
- Conversions are exported like other functions. Importing the module that defines one is enough
  to use it.
- Z never allocates behind your back. A library should keep implicit conversions free of heap
  allocation, as [`z::string`](./stdlib.md#zstring--strings) does: a `String` converts to `str` and
  `const char *` for free, but nothing converts *to* a `String`.

### The `implicit_casts` project flag

As with [operators](#the-operators-project-flag), *defining* implicit conversions is opt-in per
project: set `implicit_casts = true` in the `[build]` section of `project.zproj`. *Using* them
needs no flag, so every project that imports `z::string` can pass a `String` where a
`const char *` is expected.

```text
error: defining implicit conversions is not enabled for this project
 --> ./src/main.z:3:17
  |
3 | implicit Meters meters(double v) { Meters m = {v}; return m; }
  |                 ^^^^^^
  |
  = help: add `implicit_casts = true` to the `[build]` section of project.zproj
  = note: code in any project can use the implicit conversions a library defines
```

## Closures

`fn(PARAMS) { BODY }` is a closure: an anonymous function that can use the local variables
around it. Its return type is the type of its `return`s; to state it, put it in angle brackets
after `fn`: `fn<long>(int x) { return x; }`.

```c
int k = 5;
auto add = fn(int x) { return x + k; };       // captures `k`
io::println("{}", add(10));                   // 15

int total = 0;
auto sum = fn[&total](int x) { total += x; }; // captures `total` by reference
sum(1);
sum(2);                                       // total == 3
```

Variables a closure uses are captured automatically, read-only:

- values of 16 bytes or less (and not arrays) are copied into the closure when it is created
- larger values are captured by pointer, so the closure sees later changes and copying it stays cheap

To modify a variable, list it in brackets: `fn[&x](...)` captures `x` by reference (changes are
visible outside), and `fn[x](...)` captures a mutable copy that persists across calls of the same
closure. Listed and automatic captures can be mixed. With an explicit return type the brackets
come after it: `fn<int>[&x](int a) { ... }`. Inside methods `self` is captured like any
other variable.

Each closure has its own unnamed struct type holding its captures, and calling it directly is a
direct call to a static function, so the optimizer inlines it like hand-written code. Use `auto` to
store one. A closure can be called right away (`fn(int a) { return a * 2; }(21)`) and can return
another closure.

Closures cannot escape the function that created them through a `fn` value (see below): a `fn`
value points at the closure, whose captures live in the current stack frame. Returning a capturing
closure as a `fn` type is an error. A closure with no captures can be returned freely.

## The `fn` type

`fn<R(A, B)>` is the type of any callable taking `A, B` and returning `R`, written like a C
function type inside `fn<...>`: `fn<void()>` takes nothing and returns nothing, and
`fn<char *(const char *, int)>` returns a pointer. Parameter names are allowed and ignored. A value of this type can hold a closure or a named function, and it is what callback
parameters and fields should use:

```c
int apply(fn<int(int)> f, int x) { return f(x); }
void each(int[:] xs, fn<void(int)> f) { for (int x in xs) f(x); }
int twice(int x) { return x * 2; }

struct Handler { fn<int(int)> on; };

int c::main() {
    int k = 3;
    io::println("{}", apply(fn(int x) { return x + k; }, 1)); // 4
    io::println("{}", apply(twice, 21));                      // 42
    int total = 0;
    int xs[3] = {1, 2, 3};
    each(xs, fn[&total](int x) { total += x; });              // total == 6
    Handler h = { fn(int x) { return -x; } };
    io::println("{}", h.on(9));                               // -9
    fn<int(int)> g = null;
    if (g == null) g = twice;
    return 0;
}
```

A `fn` value is two pointers: the code and the closure's environment. It does not own the
closure, so it must not outlive it; the closures passed as arguments above live until the end of
the call. Calling it is one indirect call, which the optimizer removes when the target is known
(`apply(fn ...)` above compiles to a single add at `-O2`). `fn` values compare with `null` using
`==` and `!=`. Calling a null `fn` value crashes.

Parameter and return types must match exactly. A C function pointer cannot be converted to a `fn`
type because it has no environment; wrap the call: `fn(int x) { return p(x); }`. The other
direction works for values without captures; see [Function pointers](#function-pointers).

## Function pointers

A Z function can be used as a value: passed as an argument, stored in a function pointer or struct
field, or taken with `&`. Module functions work too (`m::triple`).

```c
int twice(int x) { return x * 2; }
static int apply(int (*fn)(int), int v) { return fn(v); }

struct Handler { int (*run)(int); };

int c::main() {
    io::println("{}", apply(twice, 21));      // 42
    io::println("{}", apply(&twice, 1));      // 2
    Handler h = { twice };
    io::println("{}", h.run(5));              // 10: calling a function-pointer field
    return 0;
}
```

If the name is overloaded, the first-declared overload is used. To hand a callback to C code that
looks it up by name, define it as `c::name` instead. Function pointers are mainly for C interop;
Z callbacks should take a [`fn` type](#the-fn-type), which also accepts closures.

A closure that captures nothing converts implicitly to a function pointer with the same parameter
and return types, so it can be passed straight to C APIs. An explicit cast works too:

```c
glfw::setFramebufferSizeCallback(window, fn(glfw::Window *w, int width, int height) {
    gl::viewport(0, 0, width, height);
});
qsort(xs, n, sizeof(int), fn(const void *a, const void *b) {
    return *(const int *)a - *(const int *)b;
});
```

A capturing closure cannot convert, because a function pointer has no environment; pass state
through the API's user-data pointer instead. The target can't be variadic or unprototyped.

A [`fn` value](#the-fn-type) converts the same way, as long as it holds no captures, meaning it was
made from a named function or a closure without captures:

```c
fn<int(const void *, const void *)> cmp = by_name;   // or a non-capturing closure
qsort(xs, n, sizeof(int), cmp);
int (*p)(const void *, const void *) = cmp;
```

A `fn` value's contents are only known at run time, so this conversion is checked then: a `null`
`fn` gives a null pointer, and a value holding captures prints an error and aborts. A literal
closure, by contrast, is checked at compile time. Calling a `fn` value costs the same either way.
A non-capturing value records its C-callable function in a static descriptor, tagged in the low bit of
its environment pointer (closure environments are at least 2-byte aligned). A `fn` struct built by
hand with an odd `env` pointer is misread, so build `fn` values from functions and closures only.

## Variadic functions

C-style variadic functions work with `<stdarg.h>` through `cdep`:

```c
cdep "stdarg.h";

int sum(int count, ...) {
    c::va_list args;
    c::va_start(args, count);
    int total = 0;
    for (int i = 0; i < count; i++) total += c::va_arg(args, int);
    c::va_end(args);
    return total;
}

// sum(3, 1, 2, 3) -> 6
```

`...` is part of the mangled signature, and non-variadic overloads are preferred over variadic
ones. For typed Z variadics, see [Variadics](./variadics.md).
