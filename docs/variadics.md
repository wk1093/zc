# Variadics

Z has two kinds of variadic functions:

| | C variadics `...` | Typed variadics `...name` |
|---|---|---|
| Declared as | `int sum(int n, ...)` | `void show(...args)` |
| Read with | `va_list`, `va_arg(ap, T)` (you must know `T`) | `args.items[i]`, each carrying its own type |
| Promotions | `char`/`short` → `int`, `float` → `double` | none: each value keeps its type |
| Callable from C | yes | yes, by building an `Args` by hand ([ABI](./abi.md#typed-variadic-packs)) |
| Backends | all | all (`native`, `llvm`, `c`) |

C variadics are covered in [Functions](./functions.md#variadic-functions). This page covers typed
variadics: a pack of arguments that records the type of each one, with no format strings
and no `va_arg`.

## Declaring and calling

End the parameter list with `...` followed by a name. Inside the function the name is a
`z::reflect::Args`. The compiler loads `z::reflect` for any module that declares or calls a
pack-taking function; import it yourself only to name its types and functions (`reflect::Any`
below).

```c
import z::io;
import z::reflect;

void show(...args) {
    for (size_t i = 0; i < args.count; i++) {
        reflect::Any a = args.items[i];
        io::println("#{}: {:t} = {:?}", i, a, a);
    }
}

struct Point { int x; int y; };

int c::main() {
    Point p = {3, 4};
    char ch = 'z';
    const char *greeting = "hi";
    show(42, 2.5f, ch, greeting, p, &p);
    return 0;
}
```

```text
#0: int = 42
#1: float = 2.5
#2: char = 'z'
#3: const char * = "hi"
#4: demo::main::Point = demo::main::Point { x: 3, y: 4 }
#5: demo::main::Point * = 0x7ffd5d2c1a7c
```

- Fixed parameters can come first: `void log(const char *level, const char *fmt, ...args)`.
- The pack may be empty: `show()` passes `count == 0`.
- Pack-taking functions are mangled and exported like any other function (the pack is one
  `Args` parameter), so they can live in a library and be called from other modules.
- Literals have their C types: `'a'` is an `int` in C, so `show('a')` reports `int = 97`. Pass a
  `char` variable, or cast with `(char)'a'`, to get a character.

### Forwarding

If the only trailing argument of a call is an `Args`, it is passed through unchanged rather
than being wrapped in a new pack:

```c
void log(const char *level, const char *fmt, ...args) {
    io::print("[{}] ", level);
    io::println(fmt, args);          // forwards the caller's pack
}
```

A single `reflect::Any` in a pack is unwrapped to the value it describes. So
`io::println("{}", args.items[0])` prints the original value, not an `Any` record.

### Lifetime

The pack and the copies of the arguments live in the caller's stack frame. They are valid
until the call returns. If you need to keep a value, copy what `data` points to.

## `z::reflect`

### Types

```c
struct Args     { const Any *items; size_t count; };   // the pack
struct Any      { const TypeInfo *type; void *data; };  // one argument
struct TypeInfo { name, display, size, align, kind, flags, count, elem, fields };
struct Field    { name, type, offset, bit_offset, bit_width, tag };
```

The exact layouts, and the meaning of `count`/`elem`/`fields` for each kind, are in
[ABI](./abi.md#layouts).

`args.len()` and `args.at(i)` are method forms of `count` and `items[i]`. `at` returns
`{null, null}` when the index is out of range.

### Kinds and flags

`TypeInfo.kind` is one of the exported constants `reflect::Z_KIND_VOID`, `Z_KIND_BOOL`,
`Z_KIND_INT`, `Z_KIND_UINT`, `Z_KIND_FLOAT`, `Z_KIND_POINTER`, `Z_KIND_ARRAY`, `Z_KIND_STRUCT`,
`Z_KIND_UNION`, `Z_KIND_ENUM`, `Z_KIND_FUNCTION` and `Z_KIND_OPAQUE`.

`TypeInfo.flags` is a bit set of `Z_FLAG_CONST`, `Z_FLAG_VOLATILE`, `Z_FLAG_CHAR`,
`Z_FLAG_C_TYPE`, `Z_FLAG_VARIADIC`, `Z_FLAG_TUPLE` and `Z_FLAG_SLICE` (`Z_FLAG_SHALLOW` is
reserved and no longer emitted).

```c
void kinds(...args) {
    for (size_t i = 0; i < args.count; i++) {
        const reflect::TypeInfo *t = args.items[i].type;
        if (t->kind == reflect::Z_KIND_STRUCT) io::println("struct with {} fields", t->count);
        else if (t->flags & reflect::Z_FLAG_CHAR) io::println("a character");
    }
}
```

### Type queries

| Function | Returns |
|---|---|
| `same(a, b)` | whether two `TypeInfo`s describe the same type (compare with this, never with `==`) |
| `is(t, code)` | whether `t` has the [type code](./abi.md#name-mangling) `code`, ignoring top-level `const`/`volatile`, e.g. `reflect::is(t, "i")` |
| `is_integer(t)` | integer, `char`, `bool` or enum |
| `is_float(t)` | `float`, `double` or `long double` |
| `is_char(t)` | a plain `char` (`Z_FLAG_CHAR`) |
| `is_string(t)` | `char *`, `const char *` or a `char` array |
| `is_record(t)` | struct or union |
| `is_bool(t)` / `is_signed(t)` | `bool` / a signed integer, signed enum or floating type |
| `is_pointer(t)` / `is_array(t)` / `is_function(t)` | the matching kind |
| `is_struct(t)` / `is_union(t)` / `is_enum(t)` | the matching kind (`is_struct` is false for tuples and slices) |
| `is_tuple(t)` / `is_slice(t)` | a tuple / a `T[:]` slice |
| `is_const(t)` / `is_c_type(t)` | `const`-qualified / a C type (`c::...`) |
| `elem_type(t)` | the pointee, array element or slice element type, else `null` |
| `type_name(t)` | readable spelling, e.g. `"const char *"` |
| `field_info(t, name)` | the `Field` named `name`, or `null` |
| `type_of(x)` | the `TypeInfo` of any expression (a one-argument pack) |
| `make(t, data)` | an `Any` viewing the object at `data` as type `t` |
| `enum_name(t, value)` | the enumerator name for `value`, or `null` |
| `enum_value(t, name, &out)` | stores the value of enumerator `name`; returns whether it exists |

### Reading values

| Function | Returns |
|---|---|
| `as_int(v)` / `as_uint(v)` | any integer, `bool`, `char` or enum value, widened to `long long` / `unsigned long long` |
| `as_float(v)` | a `float`, `double` or `long double`, or an integer converted to `double` |
| `as_str(v)` | the string held by a `char *` or `char` array, else `null` |
| `as_ptr(v)` | the pointer value of a pointer argument, else `null` |
| `field(v, i)` / `field_named(v, name)` | member `i` / `name` of a struct or union as an `Any` |
| `field_int(v, i)` | member `i` as an integer (works for bitfields, which have no address) |
| `elem(v, i)` | element `i` of an array or slice |
| `len(v)` | element count of an array or slice, string length of a string, else 0 |
| `deref(v)` | the value a non-null pointer points at, as an `Any`; else `{null, null}` |

### Writing values

Setters write through an `Any`'s `data` pointer, converting to the target type. Each returns
1 on success and 0 when the value is not of a matching kind (or `data` is null).

| Function | Accepts |
|---|---|
| `set_int(v, x)` / `set_uint(v, x)` | integers, `bool`, `char` and enums (truncated to the target width) |
| `set_float(v, x)` | `float`, `double`, `long double` |
| `set_bool(v, b)` | `bool` (and integers) |
| `set_ptr(v, p)` | pointers |
| `set_str(v, s)` | a `char *` (stores the pointer) or a `char` array (copies, truncating and terminating) |
| `set_field_int(v, i, x)` | member `i` of a record, including bitfields |

```c
Point p = {};
reflect::Any any = reflect::make(reflect::type_of(p), &p);
reflect::set_int(reflect::field_named(any, "x"), 7);   // p.x = 7
```

### Field tags

A struct member can carry a backtick tag (see [Serialization](./serialization.md#field-tags)).
Its text is `Field.tag`; these functions read the conventional `key:"value"` form:

| Function | Returns |
|---|---|
| `tag(f, key, buf, size)` | copies the value of `key` into `buf`; returns whether the key exists |
| `tag_option(f, key, opt)` | whether the comma-separated value of `key` lists `opt` (after the first item) |
| `tag_lookup(tag, key, &value, &len)` | finds `key` in raw tag text, pointing `value` into it |

```c
struct User { int id `json:"id" db:"user_id,pk"`; };
const reflect::Field *f = reflect::field_info(reflect::type_of(u), "id");
char col[32];
reflect::tag(f, "db", col, sizeof(col));                // col = "user_id,pk"
reflect::tag_option(f, "db", "pk");                     // 1
```

```c
long long total(...args) {
    long long sum = 0;
    for (size_t i = 0; i < args.count; i++) {
        reflect::Any a = args.items[i];
        if (reflect::is_integer(a.type)) sum += reflect::as_int(a);
        else if (reflect::is_float(a.type)) sum += (long long)reflect::as_float(a);
    }
    return sum;
}
```

Records reached through a pointer are fully described, so `t->elem->fields` works on a
`Node *`, including self-referential types. Use `deref` to view the pointed-to value.

### Formatting

Printing lives in [`z::io`](./stdlib.md#printing) (`io::print`, `io::println`, `io::eprint`,
`io::eprintln`, and `io::print(f, ...)`/`io::println(f, ...)` for a file). `z::reflect` provides
the formatting underneath:

| Function | Output |
|---|---|
| `format(buf, size, fmt, ...)` | into `buf`; returns the full length, like `snprintf` |
| `sformat(fmt, ...)` | a new heap string (free it with `z::free`) |
| `format_value(buf, size, any)` | one value, as `{}` would print it |

Placeholders:

| Placeholder | Meaning |
|---|---|
| `{}` | next argument |
| `{N}` | argument `N` (0-based); does not advance the implicit counter |
| `{:?}` | debug form: strings and chars quoted and escaped |
| `{:x}` / `{:X}` | integer in lower/upper-case hex |
| `{:t}` | the argument's type name |
| `{{` / `}}` | literal braces |

The text after `:` is a full spec, `[[fill]align][+][#][0][width][.precision][type]`:

| Part | Meaning |
|---|---|
| `fill` | padding character (any character, including UTF-8), only with an `align` |
| `align` | `<` left, `>` right, `^` centre. Numbers default to right, everything else to left |
| `+` | always print a sign on numbers |
| `#` | prefix `0x` / `0o` / `0b` on `x`, `X`, `o`, `b` |
| `0` | pad numbers with zeros after the sign/prefix |
| `width` | minimum width in characters (UTF-8 aware) |
| `.precision` | digits after the point for floats; maximum characters for strings |
| `type` | `?` debug, `x` `X` hex, `o` octal, `b` binary, `e` `E` exponent, `f` fixed, `t` type name |

```c
io::println("[{:>6}] [{:<6}] [{:*^9}]", 42, "ab", "mid"); // [    42] [ab    ] [***mid***]
io::println("{:+} {:.3} {:08.3} {:#x} {:b}", 5, 3.14159, 3.14159, 255, 5);
// +5 3.142 0003.142 0xff 101
```

A placeholder with no matching argument prints `<missing>`. Values print according to their
type:
- integers in decimal, `bool` as `true`/`false`, plain `char` as a character;
- enums by enumerator name;
- strings as text and other pointers as addresses;
- arrays as `[a, b]`;
- structs as `Type { field: value, ... }`, with bitfields included.

```c
io::println("{} + {} = {}", 2, 40, 2 + 40);        // 2 + 40 = 42
io::println("{1} {0} {{x}} {2:x}", "a", "b", 255); // b a {x} ff
```

### Mangled names

`demangle(mangled, buf, size)` turns a Z symbol or a bare type code into readable text. It
returns the full length, like `snprintf`.

```c
char out[128];
reflect::demangle("_ZN1z7reflect_F4sameiPQKTN_S8TypeInfoQKTN_S8TypeInfoE", out, sizeof(out));
// int z::reflect::same(const z::reflect::TypeInfo *, const z::reflect::TypeInfo *)
reflect::demangle("QKc", out, sizeof(out));             // const char *
```

`TypeInfo.name` uses the same codes as symbols, so `demangle(t->name, ...)` and
`reflect::is(t, "QKc")` work on any pack argument.

## Backends

The `llvm` and `c` backends both support typed variadics, with identical behavior (see
[ABI](./abi.md#backend-support)).
