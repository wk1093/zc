# Error Handling

Z has no exceptions. Fallible functions return a `result<T>`, and functions that may not produce a
value return an `option<T>`. Both are plain C structs, so checking them is ordinary field
access.

## `result<T>`

```c
result<int> parse_digit(char ch) {
    if (ch < '0' || ch > '9') return err("not a digit");
    return ok(ch - '0');
}
```

`result<T>` lowers to:

```c
struct { int error; const char *errmsg; T val; }
```

| Field | Meaning |
|---|---|
| `.error` | `0` on success, `1` on failure |
| `.errmsg` | the message passed to `err(...)`, or `null` on success |
| `.val` | the value passed to `ok(...)` (zeroed on failure) |

Inside a function that returns `result<T>`:

| Statement | Effect |
|---|---|
| `return ok(v);` | success with value `v` |
| `return err("msg");` | failure. The message is stored as given and not copied, so it should be a string literal or otherwise outlive the result (the compiler warns when it is a local array) |
| `return v;` | a plain value of type `T` is wrapped as `ok(v)` |
| `return other();` | a `result<T>` of the same type is returned as-is (propagation) |

`ok`, `err`, `some` and `none` can be used wherever the expected type is known: in `return`
statements, declaration initializers (`result<int> r = ok(3);`), assignments to `result`/`option`
variables, and arguments to parameters of those types. Without such a context (for example
`io::println("{}", some(3))`) the compiler reports that it cannot infer the type.

`result<void *>` works with `return ok(null);` for functions that have no meaningful value.

### Patterns

Check the result, then propagate or use it:

```c
import z::io;

result<int> sum_digits(const char *s) {
    int total = 0;
    for (; *s; s++) {
        result<int> d = parse_digit(*s);
        if (d.error) return err(d.errmsg);    // propagate the message
        total += d.val;
    }
    return total;                             // wrapped as ok(total)
}

int c::main() {
    result<int> a = sum_digits("1234");
    result<int> b = sum_digits("12x4");
    io::println("{}", a.val);                       // 10
    if (b.error) io::printf("error: %s\n", b.errmsg);   // error: not a digit
    return 0;
}
```

The compiler itself is written this way. Typical shapes are:

```c
result<zc::build::ProjectConfig *> config = load_source_project(path);
if (config.error) { /* report config.errmsg */ }
else { use(config.val); }

result<void *> build_r = build_project(cfg);
if (build_r.error) {
    io::eprintf("build failed: %s\n", build_r.errmsg ? build_r.errmsg : "unknown");
    return 1;
}
```

`r.val` has type `T` and `r.errmsg` has type `const char *` for overload resolution and typed
variadic packs, so `io::println("{}", b.errmsg)` prints it as a string.

### `.unwrap()`

`r.unwrap()` is a compiler builtin that gives `r.val` when the result is ok. What happens on an
error depends on the function it appears in:

| Enclosing function | On error |
|---|---|
| returns `result<...>` | `return err(r.errmsg);`: the message is propagated |
| `int c::main()` | prints `error: <errmsg>` to stderr and returns 1 |
| anything else | the compiler warns "`unwrap` cannot be used in this scope"; at run time it prints `error: unwrap failed: <errmsg>`, flushes stdout and calls `abort()` |

```c
result<int> sum_digits(const char *s) {
    int total = 0;
    for (; *s; s++) total += parse_digit(*s).unwrap();   // propagates "not a digit"
    return total;
}

int c::main() {
    int n = sum_digits("12x4").unwrap();   // prints "error: not a digit", exits with 1
    io::println("{}", n);
    return 0;
}
```

The receiver is evaluated once. The early return is an ordinary `return`, so pending `defer`s
run. On `result<void>`, `.unwrap()` has type `void`. Inside a `defer` body, `.unwrap()` falls
into the "anything else" case because a `defer` cannot `return`. The error message is written
to file descriptor 2 with `write`, which every supported C library (including Windows')
provides.

## `option<T>`

```c
option<int> find(const int *xs, int n, int needle) {
    for (int i = 0; i < n; i++)
        if (xs[i] == needle) return some(i);
    return none;
}

int c::main() {
    int xs[3] = { 5, 6, 7 };
    option<int> at = find(xs, 3, 7);
    if (at.has) io::println("{}", at.val);                 // 2
    io::println("{}", unwrap_or(find(xs, 3, 9), -1));      // -1
    return 0;
}
```

`option<T>` lowers to `struct { int has; T val; }`.

- `return some(v);` returns a value, and `return none;` returns nothing.
- `unwrap_or(opt, fallback)` gives `opt.val` if `opt.has`, else `fallback`. `opt` and `fallback`
  are each evaluated exactly once.
- `unwrap_or` also works on results: `unwrap_or(r, fallback)` gives `r.val` unless `r.error` is set.

Types compose: `option<result<int>>` and `result<void *>` are valid. The standard library uses
`option<int>` for `string::contains`, which returns the match index.

## See also

- [Types](./types.md#result-and-option-types)
- [Standard Library](./stdlib.md): `z::new` returns `result<void *>`.
