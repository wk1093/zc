# Standard Library (`zstd`)

The standard library lives in `zstd/` in the repository. It is a regular Z project
(`name = z`, `target = lib`). To build it:

```sh
zc build zstd        # -> zstd/build/libzlang.so by default
zc install zstd      # installs libzlang.so and libzlang.a into ~/.local/lib/z (/usr/local under sudo)
```

To use it, add its build directory to `lib_dirs`:

```ini
[build]
lib_dirs = /path/to/zc/zstd/build
```

For an installed toolchain, zc finds the standard library next to its executable. Pass
`--static` to use the archive when available, including when building `zc` itself (see
[`[linkage]`](./build-system.md#linkage)). A static link only pulls in the functions a
program uses ([partial linking](./build-system.md#partial-linking)), so the parts of a module
you don't call cost nothing.

| Module | Import | Use as | Source |
|---|---|---|---|
| `z` | `import z;` | `z::malloc(...)` | `zstd/src/root.z` |
| `z::io` | `import z::io;` | `io::println("{}", ...)` | `zstd/src/io.z` |
| `z::vec` | `import z::vec;` | `vec::Vec<T>` | `zstd/src/vec.z` |
| `z::reflect` | `import z::reflect;` | `reflect::Any`, `reflect::sformat(...)` | `zstd/src/reflect.z` |
| `z::fmt` | `import z::fmt;` | `fmt::println("{:>8}", x)` | `zstd/src/fmt.z` |
| `z::string` | `import z::string;` | `string::String`, `string::concat(...)` | `zstd/src/string.z` |
| `z::map` | `import z::map;` | `map::Map<K, V>`, `map::StrMap<V>` | `zstd/src/map.z` |
| `z::path` | `import z::path;` | `path::join(a, b)` | `zstd/src/path.z` |
| `z::fs` | `import z::fs;` | `fs::read(p, &n)` | `zstd/src/fs.z` |
| `z::alloc` | `import z::alloc;` | `alloc::Arena`, `alloc::make<T>(&a)` | `zstd/src/alloc.z` |
| `z::serial` | `import z::serial;` | `serial::Node`, `serial::last_error()` | `zstd/src/serial.z` |
| `z::json`, `z::toml`, `z::yaml`, `z::msgpack` | `import z::json;` … | `json::encode(v)`, `json::decode(text, &v)` | `zstd/src/{json,toml,yaml,msgpack}.z` |
| `z::linalg` | `import z::linalg;` | `linalg::vec3`, `m * v` | `zstd/src/linalg.z` |
| `z::complex` | `import z::complex;` | `complex::cx(1, 2) * z` | `zstd/src/complex.z` |
| `z::atomic` | `import z::atomic;` | `atomic::Atomic<long>`, `atomic::Spinlock` | `zstd/src/atomic.z` |
| `z::hash` | `import z::hash;` | `hash::sha256_hex(data, n)` | `zstd/src/hash.z` |
| `z::sort` | `import z::sort;` | `sort::sort(xs)`, `sort::sort_by(xs, less)` | `zstd/src/sort.z` |
| `z::time` | `import z::time;` | `time::Instant::now()`, `time::sleep(d)` | `zstd/src/time.z` |
| `z::rand` | `import z::rand;` | `rand::Rng::new(seed)`, `rng.range(lo, hi)` | `zstd/src/rand.z` |
| `z::os` | `import z::os;` | `os::name()`, `os::cpu_count()` | `zstd/src/os.z` |
| `z::env` | `import z::env;` | `env::get_or("HOME", "/")` | `zstd/src/env.z` |
| `z::process` | `import z::process;` | `process::run("ls", "-l")` | `zstd/src/process.z` |
| `z::dl` | `import z::dl;` | `dl::Library::open_name("m")` | `zstd/src/dl.z` |
| `z::regex` | `import z::regex;` | `regex::Regex::compile("a+").unwrap()` | `zstd/src/regex.z` |
| `z::thread` | `import z::thread;` | `thread::spawn(fn() { ... })`, `thread::Mutex`, `thread::Channel<T>` | `zstd/src/thread.z` |
| `z::cstdio`, `z::cstdlib`, `z::cstring`, `z::cctype` | `import z::cstdio;` … | `cstdio::fopen(...)` | `zstd/src/cstd/*.zgen` (bindgen) |

Example:

```c
import z;
import z::io;
import z::string;
import z::vec;

int c::main() {
    char *greeting = string::concat("hello, ", "world");
    io::println("{}", greeting);                       // hello, world
    option<int> at = string::contains(greeting, "world");
    if (at.has) io::println("{}", at.val);             // 7
    z::free(greeting);

    vec::Vec<const char *> names = vec::Vec<const char *>::new();
    names.push("ada");
    names.push("grace");
    names.insert(0, "alan");
    for (size_t i = 0; i < names.length; i++) io::println("{}", names.get(i));
    names.free();
    return 0;
}
```

## `z` — memory

Thin wrappers over the C allocator (`root.z`, namespace `z`):

```c
void *malloc(size_t size);
void *realloc(void *ptr, size_t size);
void *calloc(size_t num, size_t size);
void *memcpy(void *dest, const void *src, size_t n);
void *memset(void *s, int c, size_t n);
void *memmove(void *dest, const void *src, size_t n);
void free(void *ptr);
result<void*> new(size_t size);     // err("Memory allocation failed") on failure
```

```c
result<void *> mem = z::new(16);
if (!mem.error) z::free(mem.val);
```

## `z::io` — console, files, processes

Importing `z::io` also exports `stdio.h` and `stdlib.h` to your module, so `c::printf` and
similar functions become available.

### Printing

`print` and `println` take a format string and a [typed variadic pack](./variadics.md): every
argument carries its type, so the placeholders need no type letters. The placeholder syntax
(`{}`, `{N}`, `{:>8}`, `{:.3}`, `{:#x}`, `{:?}`, …) is described in
[variadics.md](./variadics.md#formatting); `{{` and `}}` are literal braces.

```c
void print(const char *fmt, ...args);                      // stdout
void println(const char *fmt, ...args);                    // stdout, then a newline
void eprint(const char *fmt, ...args);                     // stderr
void eprintln(const char *fmt, ...args);
void print(cstdio::FILE *f, const char *fmt, ...args);     // an open file (null is ignored)
void println(cstdio::FILE *f, const char *fmt, ...args);
```

A file handle from `io::open_write` (a `void *`) can be passed as `f` directly. Single values can
also be printed without a format string: `io::println(42)`, `io::print(2.5)`,
`io::println(c::stderr, "text")` (overloads for `int`, `unsigned`, `long`, `unsigned long`,
`float`, `double`, `char`, `const char *` and `void *`; a lone string is printed as-is).

```c
import z::io;

int c::main() {
    double r = 2.5;
    io::println("r = {}, r * 2 = {}", r, r * 2);   // r = 2.5, r * 2 = 5
    io::println("{:?}", "quoted");                // "quoted"
    io::println("plain text");
    return 0;
}
```

The C-style `printf` family is kept for code that prefers format letters:

```c
void printf(const char* fmt, ...);
int  eprintf(const char *fmt, ...);                           // to stderr
int  fprintf(void *f, const char *fmt, ...);                  // to an open file
int  fprint(void *f, const char *fmt, ...);                   // the same as fprintf
int  format(char *buffer, size_t size, const char *fmt, ...); // snprintf
int  snprintf(char *buffer, size_t size, const char *fmt, ...);
void *stderr_handle();
```

### Reading and writing

```c
// stdin / stdout
void   readline(char *buffer, size_t size);
size_t read(char *buffer, size_t size);
void   write(const char *buffer, size_t size);
void   flush();

// open files (void* handles are FILE*)
void  *open_read(const char *filename);
void  *open_write(const char *filename);
void  *open_append(const char *filename);
void  *fopen(const char *filename, const char *mode);
int    close(void *f);
int    fclose(void *f);
size_t readline(void *f, char *buffer, size_t size);   // returns length, 0 at EOF
size_t read(void *f, char *buffer, size_t size);
char  *fgets(char *buffer, size_t size, void *f);
void   write(void *f, const char *buffer, size_t size);
size_t readline(cstdio::FILE* f, char *buffer, size_t size);
size_t read(cstdio::FILE* f, char *buffer, size_t size);
void   write(cstdio::FILE* f, const char *buffer, size_t size);
void   flush(cstdio::FILE* f);

// whole files by name
size_t read(const char *filename, char *buffer, size_t size);
size_t readline(const char *filename, char *buffer, size_t size);  // first line
void   write(const char *filename, const char *buffer, size_t size); // truncate
void   append(const char *filename, const char *buffer, size_t size);
```

```c
const char *path = "notes.txt";
const char *text = "first line\nsecond line\n";
io::write(path, text, string::len(text));
void *f = io::open_read(path);
char row[64];
while (io::readline(f, row, sizeof(row)) > 0) io::print("{}", row);
io::close(f);
```

### Processes and environment

```c
void *popen(const char *cmd, const char *mode);
int   pclose(void *pipe);
int   run(const char *cmd);              // system()
const char *env(const char *name);       // getenv()
```

### Terminals

```c
int is_terminal(cstdio::FILE *f);              // 1 for an interactive terminal; 0 for files, pipes, NUL
result<io::TermSize> terminal_size(cstdio::FILE *f);   // .cols, .rows; an error when not a terminal
```

Both also take the `void *` handles from `io::open_*`. Check `io::is_terminal(c::stdout)` before
printing colours or progress bars, and call `os::enable_vt()` once so Windows consoles interpret
ANSI escape codes.

## `z::vec` — growable arrays

`Vec<T>` is a [generic](./types.md#generics) struct with public fields:

```c
struct Vec { T *data; size_t length; size_t capacity; };
```

| Method | Description |
|---|---|
| `void push(T value)` | append |
| `T get(size_t index)` | element, or a zero value if out of range |
| `void set(size_t index, T value)` | no-op if out of range |
| `void insert(size_t index, T value)` | insert before `index` |
| `void remove(size_t index)` | remove and shift down |
| `void pop()` | drop the last element |
| `void clear()` | set `length` to 0 |
| `void resize(size_t new_length)` | grow or shrink `length` |
| `void reserve(size_t new_capacity)` | ensure capacity |
| `void shrink_to_fit()` | release spare capacity |
| `void free()` | free the storage |

Create one with `vec::Vec<T>::new()` (or `vec::Vec<T>::with_capacity(n)`); these are
[static functions](./functions.md#static-functions). The generic methods are instantiated in
your module; the imports they need (`z`) are added automatically:

```c
import z::vec;

vec::Vec<int> v = vec::Vec<int>::new();
v.push(10);
```

## `z::fmt` — formatting

Formatting built on [typed variadics](./variadics.md): every argument carries its type, so there is
no `%d`/`%s` to get wrong. The placeholder syntax (`{}`, `{N}`, `{:>8}`, `{:.3}`, `{:#x}`, `{:?}`,
…) is described in [variadics.md](./variadics.md#formatting). Calls with typed variadic arguments
need `z::reflect`; it is loaded automatically, so `import z::fmt;` is enough.

| Function | Description |
|---|---|
| `print(fmt, ...)` / `println(fmt, ...)` | stdout |
| `eprint` / `eprintln` | stderr |
| `fprint(FILE *, fmt, ...)` / `fprintln` | any `cstdio::FILE *` |
| `char *format(fmt, ...)` | a new heap string (free with `z::free`) |
| `size_t bufformat(buf, size, fmt, ...)` | into `buf`, like `snprintf`; returns the full length |
| `void write(string::String *, fmt, ...)` | append to a `String` |
| `char *concat(...)` | every argument formatted with `{}` and joined |
| `char *bytes(n)` | human-readable size: `1.5 KiB`, `512 B` |
| `char *duration(seconds)` | `2m5s`, `4.2ms`, … |

```c
import z::fmt;

int c::main() {
    fmt::println("{:<6}|{:>6}|{:^7}|", "left", 42, "mid");   // left  |    42|  mid  |
    char *s = fmt::concat("x=", 1, ", y=", 2.5);           // "x=1, y=2.5"
    fmt::println("{} ({})", s, fmt::bytes(1536));           // x=1, y=2.5 (1.5 KiB)
    return 0;
}
```

## `z::string` — strings

Z has three kinds of text:

| Kind | What it is | Owns the text? |
|---|---|---|
| `str` | built-in `{ptr, len}` view of someone else's text (`const char[:]`); see [types](./types.md#str) | no |
| `string::String` | growable heap buffer, always NUL-terminated | yes: copied in, freed with `free()` |
| `char *` | C string | depends on the API |

The conversions never allocate:

| From → to | How |
|---|---|
| string literal → `str` | at compile time (`len` = characters, without the NUL) |
| `const char *` / `char[N]` → `str` | the text up to the first NUL (`strlen`; null is empty) |
| `String` → `str` | its buffer and length (`String::as_str`) |
| `String` → `const char *` | its buffer, which always has a NUL at `data[len]` (`String::as_cstr`) |
| `str` → `const char *` | **not implicit**: a `str` need not be NUL-terminated. Use `s.copy_to(buf, n)`, `string::to_cstr(s)` (allocates) or `s.ptr` when you know it is terminated |
| anything → `String` | **not implicit**: `String s = "abc";` is an error. Use `String::from`, `clone` or `string::format` |

So a function that only reads text should take a `str`. It accepts literals, `char *`, arrays,
`String`s and other `str`s. `str` itself (and its methods: `trim`, `find`, `split_once`, …) needs no
import.

```c
import z;
import z::io;
import z::string;
import z::cstdio;

void greet(str name) { io::println("hello, {} ({} chars)", name, name.len); }

int c::main() {
    greet("bob");                                // literal -> str
    string::String s = string::String::from("  Ada  ");
    defer s.free();
    s.trim();
    greet(s);                                     // String -> str
    cstdio::puts(s);                              // String -> const char * (NUL-terminated)

    str line = "key = value";
    str k, v;
    if (line.split_once("=", &k, &v)) io::println("[{}] [{}]", k.trim(), v.trim());
    char *c = string::to_cstr(v.trim());          // str -> heap C string (free it)
    z::free(c);
    return 0;
}
```

Passing a `String` to a C `...` parameter is never converted, so it is an error. Write
`io::printf("%s", s.cstr())`. The `{}` printers (`io::println("{}", s)`) print a `String` or a
`str` as its text, and `{:?}` quotes it.

### `String`

`String` (`data`, `len`, `cap`) is a growable byte string that owns its buffer. It also works as a
string builder. A zero value (`String s = {};`) is a valid empty string. Text only gets in by being
copied, and nothing frees it but `free()`.

| Constructor | Description |
|---|---|
| `String::new()` / `String::with_capacity(n)` | empty |
| `String::from(text)` / `String::from_n(ptr, n)` | a heap copy of `text` (any `str`) |
| `string::format(fmt, ...)` | formatted, like `fmt::format` |
| `s.clone()`, `s.substr(start, n)` | copies of another `String` |

`string::new()`, `string::with_capacity()`, `string::from()` and `string::from_n()` are the same
as the static functions.

| Method | Description |
|---|---|
| `push(text)`, `push_n(ptr, n)`, `push_char(c)`, `push_str(&other)` | append a copy |
| `pushf(fmt, ...)` | append formatted text |
| `write(...)` | append every argument formatted with `{}` |
| `as_str()` | the whole string as a `str` (no copy) |
| `cstr()` | the buffer as a writable `char *` (no copy; `""` when empty) |
| `length()`, `is_empty()`, `at(i)`, `last()` | access |
| `insert(at, text)`, `remove(at, n)`, `truncate(n)`, `pop()`, `clear()` | edit |
| `find(needle, from)` (`-1` if absent), `contains`, `starts_with`, `ends_with`, `equals` | search (`str` arguments) |
| `replace(from, to)` (returns the count), `trim()`, `to_upper()`, `to_lower()` | transform in place |
| `take()` | give up the buffer as a heap `char *` (free it with `z::free`) |
| `free()` | release the buffer |

| Operator | Description |
|---|---|
| `a == b`, `a != b` | compare contents (`String` with `String` or any `str`) |
| `s += text`, `s += other`, `s += 'c'` | append a copy |
| `s[i]` | the character at `i`, writable (not bounds-checked) |

```c
string::String sb = string::String::new();
defer sb.free();
sb.push("hello");
sb.pushf(", {}!", "world");
sb.replace("l", "L");            // "heLLo, worLd!"
```

### `str` helpers

```c
char *to_cstr(str s);                  // heap copy with a NUL (free it)
str   view(const char *text, size_t n);   // the first n bytes at text, not copied
```

### C strings

The C-string helpers accept null as `""`:

```c
size_t len(const char *s);                     // also: strlen
char  *dup(const char *s);                     // malloc'd copy
char  *ndup(const char *s, size_t n);
int    cmp(const char *a, const char *b);      // also: strcmp
int    ncmp(const char *a, const char *b, size_t n);   // also: strncmp
char  *chr(const char *s, int c);              // also: strchr
char  *rchr(const char *s, int c);             // also: strrchr
char  *find(const char *s, const char *needle);        // also: strstr
void  *mem_copy(void *dst, const void *src, size_t n); // also: memcpy
void  *mem_move(void *dst, const void *src, size_t n); // also: memmove
char  *copy_n(char *dst, const char *src, size_t n);   // also: strncpy
int    is_digit(char ch);
int    is_space(char ch);
int    cformat(char *buffer, size_t size, const char *fmt, ...);   // printf-style

size_t split(const char *str, char delim, char **tokens, size_t max_tokens);
size_t split(const char *str, const char *delims, char **tokens, size_t max_tokens);
size_t trim(char *str);                                   // in place; returns new length
size_t trim(const char *str, const char **out_start);     // returns span length
option<int> contains(const char *str, const char *substr);   // index of first match
bool   replace(char *str, const char *old_substr, const char *new_substr, size_t max_len);
char  *concat(const char *str1, const char *str2);
char  *join(const char **strings, size_t count, const char *delimiter);

char  *to_string(int value);           // also: size_t, double, const char *, bool,
                                       //       const void *, unsigned long long
```

The caller must free (with `z::free`) the strings returned by `dup`, `ndup`, `concat`, `join`,
`to_string` and the `split` tokens. `replace` replaces the first occurrence in place. It returns
`false` if the substring is not found or the result would exceed `max_len`.

```c
char *tokens[4];
size_t n = string::split("a,b,c", ',', tokens, 4);        // 3
const char *parts[3] = { "x", "y", "z" };
char *joined = string::join(parts, 3, "-");               // "x-y-z"
char buf[64] = "  padded  ";
size_t len = string::trim(buf);                           // buf = "padded", len = 6
char line[32] = "cat sat";
bool replaced = string::replace(line, "cat", "dog", sizeof(line) - 1);   // "dog sat"
```

## `z::map` — hash maps

Open-addressing hash maps with linear probing. A zero value is an empty map.

- `Map<K, V>` hashes and compares keys **by bytes** (`memcmp`), so it suits integers, pointers,
  enums and plain structs without padding.
- `StrMap<V>` has C-string keys, compared by content. It stores its own copies of the keys.

| Method | Description |
|---|---|
| `set(key, val)` | insert or overwrite |
| `V *get(key)` | pointer to the value, or `null` |
| `V get_or(key, fallback)` | the value, or `fallback` |
| `V *entry(key)` | pointer to the value, inserting a zeroed one if absent |
| `has(key)`, `remove(key)`, `size()`, `clear()`, `free()` | |
| `next(&it, &key, &val)` | iterate: start with `size_t it = 0`, loop while it returns 1 |

```c
import z::map;

map::StrMap<int> counts = {};
const char *words[] = {"a", "b", "a"};
for (int i = 0; i < 3; i++) (*counts.entry(words[i]))++;
size_t it = 0; const char *k; int n;
while (counts.next(&it, &k, &n)) fmt::println("{} {}", k, n);   // a 2, b 1 (any order)
counts.free();
```

## `z::path` — paths

String operations on `/`-separated paths; nothing touches the file system. Functions returning
`char *` allocate (free with `z::free`); `base` and `ext` return pointers into their argument.

| Function | Example |
|---|---|
| `is_abs(p)` | `is_abs("/a") == 1` |
| `join(a, b)`, `join(a, b, c)` | `join("src", "main.z")` → `src/main.z` (an absolute `b` wins) |
| `base(p)` | `base("a/b.tar.gz")` → `b.tar.gz` |
| `dir(p)` | `dir("a/b.z")` → `a`; `dir("b.z")` → `.` |
| `ext(p)` | `ext("a/b.tar.gz")` → `.gz` |
| `stem(p)` | `stem("a/b.z")` → `b` |
| `with_ext(p, e)` | `with_ext("lib/a.c", ".o")` → `lib/a.o` |
| `clean(p)` | `clean("/a/./b/../c//")` → `/a/c` |
| `split(p, &storage, parts, max)` | components; free `storage` afterwards |

## `z::fs` — files and directories

Fallible functions return [`result<T>`](./types.md); on failure `.error` is set and `.errmsg` holds
the `strerror` text.

| Function | Description |
|---|---|
| `result<Info> stat(p, follow)` | `size`, `mtime_sec`, `mtime_nsec`, `mode`, `is_dir`, `is_file`, `is_link` |
| `exists(p)`, `is_dir(p)`, `is_file(p)`, `size(p)` | quick queries |
| `result<char *> read(p, &len)` | whole file, NUL-terminated (`len` may be `null`) |
| `write(p, text)`, `write(p, data, n)`, `append(p, text)` | returns `result<size_t>` |
| `copy(from, to)`, `rename(from, to)` | |
| `mkdir(p)`, `mkdir_all(p)` | `mkdir_all` creates parents and accepts existing directories |
| `result<vec::Vec<char *>> list(p)` | sorted entry names (no `.`/`..`); release with `free_list` |
| `walk(root, visit)` | calls the [`fn`](./functions.md#the-fn-type) `visit(path, is_dir)` for every entry below `root`; a non-zero return stops |
| `remove(p)`, `remove_all(p)` | `remove_all` deletes a whole tree |
| `cwd()`, `chdir(p)`, `canonical(p)`, `temp_dir(prefix)` | |

```c
import z::fs;
import z::fmt;

int c::main() {
    size_t n = 0;
    auto r = fs::read("config.txt", &n);
    if (r.error) {
        fmt::eprintln("cannot read config.txt: {}", r.errmsg);
        return 1;
    }
    fmt::println("{} bytes", n);
    z::free(r.val);
    return 0;
}
```

## `z::alloc` — allocators

`Allocator` is a small interface (a context pointer plus `alloc`/`resize`/`free` function pointers)
so code can take any allocation strategy:

| Method | Description |
|---|---|
| `alloc(size)`, `alloc_aligned(size, align)`, `zalloc(size)` | allocate (`zalloc` zeroes) |
| `resize(p, old_size, new_size)` | grow or shrink |
| `free(p, size)` | release |
| `strdup(s)` | copy a string |

| Allocator | Description |
|---|---|
| `alloc::heap()` | `malloc`/`free` |
| `alloc::arena(chunk_size)` → `Arena` | bump allocator; `alloc`, `strdup`, `used()`, `reset()` (keep memory), `free()`; `allocator()` adapts it (its `free` is a no-op) |
| `alloc::pool(obj_size)` → `Pool` | fixed-size objects with a free list: `get()`, `put(p)`, `live_count()`, `free()` |
| `alloc::tracker(parent)` → `Tracker` | forwards to `parent` and counts `live_bytes`, `live_allocs`, `peak_bytes`; useful in tests to find leaks |

`alloc::retain_heap(step)` tunes the C allocator for programs that allocate heavily and exit
soon after, such as compilers. The heap grows in steps of `step` bytes, freed memory is not
returned to the system, and large blocks come from the heap instead of separate mappings.
This saves page faults. It returns `false` where it is unsupported (Windows, or a C library
without glibc's `mallopt`).

Typed helpers are [generic functions](./types.md#generics):

```c
import z::alloc;

struct Point { int x; int y; };

int c::main() {
    alloc::Arena arena = alloc::arena(4096);
    alloc::Allocator a = arena.allocator();
    Point *p = alloc::make<Point>(&a);           // one zeroed Point
    int *nums = alloc::make_n<int>(&a, 100);     // 100 zeroed ints
    p->x = nums[0];
    arena.free();                                // releases everything at once
    return 0;
}
```

`alloc::destroy(&a, p)` and `alloc::destroy_n(&a, p, n)` free them through a non-arena allocator.

## `z::hash` — SHA-256

```c
import z::hash;

char *hex = hash::sha256_hex("abc", 3);    // "ba7816bf..." (release with z::free)

hash::Sha256 h;                             // incremental
h.init();
h.update(part1, n1);
h.update(part2, n2);
unsigned char digest[32];
h.finish(digest);
char *text = hash::hex(digest, 32);
```

`hash::sha256(data, n, digest)` hashes a buffer in one call. The package manager uses it to verify
downloaded archives.

## `z::serial`, `z::json`, `z::toml`, `z::yaml`, `z::msgpack` — serialization

Encode and decode any struct, array, slice, `Vec`, enum or scalar through its type
information, with Go-style field tags choosing names and options:

```c
struct User { int id `json:"id"`; char *name `json:"name"`; char *token `json:"-"`; };

char *text = json::encode(user);              // {"id":1,"name":"ada"}
User back = {};
if (!json::decode(text, &back)) io::println("{}", serial::last_error());
```

All four formats share `serial::Node` trees, so new formats are short to write. See
[Serialization](./serialization.md).

## `z::linalg` — vectors and matrices

GLSL-style linear algebra for graphics and geometry:

- Vectors: `vec2`..`vec4` (float), `dvec2`..`dvec4` (double) and `ivec2`..`ivec4` (int), with
  fields `x`, `y`, `z`, `w`.
- Matrices: `mat2`..`mat4` (float) and `dmat2`..`dmat4` (double). They are column-major: `m[c]`
  is column `c`, and `m[c][r]` is the element in row `r`.

The module defines [operators](./functions.md#operator-overloading) for them, which importers
can use without enabling `operators` themselves:

- Vectors work component-wise: `a + b`, `a * b`, `v * 2.0f`, `2.0f * v`, `-v`, `a == b`, `v[i]`,
  and `v += w`.
- Matrices support `m * m`, `m * v`, `m * s`, `m + m` and `m[c][r]`.

```c
import z::linalg;

linalg::mat4 model = linalg::mat4::translate((linalg::vec3){0, 0, -5}) * linalg::mat4::rotate_y(0.5f);
linalg::mat4 mvp = linalg::mat4::perspective(1.0f, 16.0f / 9.0f, 0.1f, 100.0f) * model;
linalg::vec4 p = mvp * (linalg::vec4){1, 1, 1, 1};
linalg::vec3 n = a.cross(b).normalize();
linalg::vec2 uv = p.xy;   // a swizzle
option<linalg::mat4> inv = mvp.inverse();
```

**Vectors:**

- Construction (associated functions): `vec3::new(x, y, z)`, `ivec2::new(x, y)` and so on, and
  `vec3::splat(s)`, which sets every component to `s`.
- Methods: `a.dot(b)`, `a.cross(b)` (2D gives the `z` of the 3D product), `v.length()`,
  `v.length_sq()`, `a.distance(b)`, `v.normalize()`, `a.lerp(b, t)`, `i.reflect(n)` and
  `a.approx_eq(b, eps)` for the float and double vectors; `a.min(b)`, `a.max(b)`,
  `v.clamp(lo, hi)` and `v.abs()` for all of them.
- Conversions: `v.extend(w)` adds a component (`vec2` to `vec3`, `vec3` to `vec4`), and
  `v.to_dvec3()`, `v.to_ivec2()` and so on change the component type.
- Swizzles are [properties](./functions.md#properties): `v.xy`, `v.zyx`, `v.wzyx` and every
  other ordering of two or more distinct components. They return a new vector, so they cannot be
  assigned to. Repeated components (`v.xx`) are not provided; write `(vec2){v.x, v.x}`.

**Matrices:**

- Construction: `mat4::identity()`, `mat4::diagonal(s)` and `mat4::cols(c0, c1, c2, c3)`
  (likewise for each size).
- Methods: `m.transpose()`, `m.determinant()`, `a.approx_eq(b, eps)`, and `m.inverse()`, which
  returns an `option`: `none` for a singular matrix.
- Transform builders for `mat4`: `mat4::translate(t)`, `mat4::scale(s)`,
  `mat4::rotate(angle, axis)`, `mat4::rotate_x/y/z(angle)`, `mat4::perspective(fovy, aspect, near, far)`,
  `mat4::ortho(...)` and `mat4::look_at(eye, center, up)`.

## `z::complex` — complex numbers

`complex` holds `double` parts and `complexf` holds `float` parts. Both have the fields `re` and
`im`. Build values with `cx(re, im)` / `cxf(re, im)` or `polar(r, theta)` / `polarf`.

The operators `+ - * /`, unary `-`, `==` and `!=` work between complex values and with a real
scalar on either side. Compound assignment works too. Division uses Smith's algorithm, so it does
not overflow for large parts.

```c
import z::complex;

complex::complex a = complex::cx(1.0, 2.0);
complex::complex b = 2.0 * a / complex::cx(3.0, -1.0) + 1.0;
double r = complex::abs(b);
complex::complex w = complex::exp(complex::cx(0.0, 3.14159265));   // ≈ -1
```

The functions are overloaded for both types and follow C's `<complex.h>`:

- `abs`, `arg`, `norm` (|z|²), `conj`, `proj` and `is_nan`.
- `exp`, `log`, `sqrt` and `pow` (with a complex or real exponent).
- `sin`, `cos`, `tan`, `sinh`, `cosh` and `tanh`.
- The inverses (principal values): `asin`, `acos`, `atan`, `asinh`, `acosh` and `atanh`.
- Conversions: `to_float` and `to_double`.

C's `_Complex` type is not supported; use this module instead. Values passed to C functions that
take `double _Complex` need a wrapper.

## `z::atomic` — atomic values

`Atomic<T>` wraps an integer or pointer `T` (1, 2, 4 or 8 bytes) that is shared between threads.
Plain methods are sequentially consistent; the variants with a suffix use weaker orderings.

| Method | Operation |
|---|---|
| `load()`, `load_relaxed()`, `load_acquire()` | atomic read |
| `store(v)`, `store_relaxed(v)`, `store_release(v)` | atomic write |
| `swap(v)` | exchange; returns the old value |
| `compare_exchange(&expected, desired)`, `compare_exchange_weak(...)` | CAS; on failure, writes the current value to `expected` |
| `cas(expected, desired)` | CAS; returns whether it succeeded |
| `fetch_add(v)`, `fetch_add_relaxed(v)`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor` | read-modify-write; returns the old value (integers only) |
| `inc()`, `dec()` | add or subtract 1; returns the new value |

`Spinlock` provides `lock()`, `try_lock()` and `unlock()`. The free functions `fence()`,
`fence_acquire()`, `fence_release()` and `signal_fence()` emit memory fences. The orderings are
available as `atomic::RELAXED` .. `atomic::SEQ_CST`.

```c
import z::atomic;

atomic::Atomic<long> hits;          // zero-initialized global
atomic::Atomic<Node *> head;

void *worker(void *arg) {
    for (int i = 0; i < 1000; i++) hits.inc();
    Node *n = make_node();
    do n->next = head.load(); while (!head.cas(n->next, n));
    return arg;
}
```

Like every generic method, the integer-only methods are instantiated only when used, so
`Atomic<Node *>` works for loads, stores, `swap` and `cas`. The module is built on the
[atomic builtins](./syntax.md#atomics), which can also be used directly.

## `z::sort` — sorting and searching

Every function takes a slice (`T[:]`). Arrays convert, so `sort::sort(arr)` sorts a whole array
and `sort::sort(arr[2:])` part of one; for a `vec::Vec<T>` pass `v.iter()`. The plain forms order
by `<`. The `_by` forms take an ordering `less(a, b)` that returns whether `a` goes before `b`. It
is a closure or a function, passed as its own type rather than a `fn` value, so the comparison is
a direct call that the optimizer inlines.

| Function | Result |
|---|---|
| `sort(xs)`, `sort_by(xs, less)` | sorts in place: introsort, O(n log n) worst case, not stable |
| `is_sorted(xs)`, `is_sorted_by(xs, less)` | whether the slice is in order |
| `lower_bound(xs, key)`, `upper_bound(xs, key)` | the first index not less than / greater than `key` in a sorted slice |
| `search(xs, key)`, `search_by(xs, key, less)` | `result<size_t>`: the index of an equal element, or the error `"not found"` |
| `min(xs)`, `max(xs)`, `min_by(xs, less)`, `max_by(xs, less)` | `result<T>`: the first smallest / largest element, or the error `"empty slice"` |
| `reverse(xs)`, `swap(&a, &b)` | reverses in place; exchanges two values |

```c
import z::io;
import z::sort;

struct Person { const char *name; int age; };

int c::main() {
    int xs[6] = {5, 1, 4, 1, 3, 9};
    sort::sort(xs);                                            // 1 1 3 4 5 9
    io::println("{}", sort::search(xs, 4).unwrap());           // 3
    io::println("{}", unwrap_or(sort::search(xs, 7), 99));     // 99 (not found)

    Person people[3] = {{"ada", 36}, {"grace", 85}, {"linus", 21}};
    sort::sort_by(people, fn(Person a, Person b) { return a.age < b.age; });
    io::println("{}", people[0].name);                         // linus
    return 0;
}
```

## `z::time` — clocks and dates

`Instant` reads the monotonic clock, which never jumps when the system time changes; use it to
measure elapsed time. `Duration` is a signed count of nanoseconds.

| API | Meaning |
|---|---|
| `Duration::nanos(n)`, `micros(n)`, `millis(n)`, `secs(n)`, `secs_f(s)` | build a duration |
| `d.as_nanos()`, `as_micros()`, `as_millis()`, `as_secs()`, `as_secs_f()` | read it (whole units truncate toward zero) |
| `d.plus(other)`, `d.minus(other)` | arithmetic |
| `Instant::now()`, `t.elapsed()`, `t.since(earlier)`, `t.after(d)` | monotonic clock readings and differences |
| `sleep(d)` | suspends the thread for at least `d` (millisecond resolution on Windows) |
| `unix_secs()`, `unix_millis()` | wall-clock time since 1970-01-01 UTC |
| `utc(secs)`, `local(secs)` | `result<DateTime>`: calendar fields (`year`, `month` 1–12, `day`, `hour`, `minute`, `second`, `weekday` 0 = Sunday, `yearday`) |
| `format(buf, cap, fmt, dt)` | `result<size_t>`: `strftime` text, or the error `"buffer too small"` |

```c
import z::io;
import z::time;

int c::main() {
    time::Instant start = time::Instant::now();
    time::sleep(time::Duration::millis(20));
    io::println("took {} ms", start.elapsed().as_millis());

    char buf[32];
    time::DateTime now = time::utc(time::unix_secs()).unwrap();
    time::format(buf, sizeof(buf), "%Y-%m-%d %H:%M:%S", now).unwrap();
    io::println("{} UTC", buf);
    return 0;
}
```

## `z::rand` — random numbers

`Rng` is a xoshiro256** generator: fast, 32 bytes of state, and the same sequence for the same
seed on every platform. `Rng::from_entropy()` seeds it from `/dev/urandom` (from the clocks on
Windows). It is not suitable for cryptography.

| API | Result |
|---|---|
| `Rng::new(seed)`, `Rng::from_entropy()` | a generator |
| `rng.next_u64()`, `next_u32()`, `next_f64()` | random bits; a double in [0, 1) |
| `rng.below(n)`, `rng.range(lo, hi)`, `rng.range_f64(lo, hi)` | uniform in [0, n) / [lo, hi); the integer forms are unbiased |
| `rng.chance(p)` | `true` with probability `p` |
| `rng.fill(buf, n)` | fills `n` bytes |
| `shuffle(&rng, xs)` | uniformly random order (Fisher–Yates) |
| `choose(&rng, xs)` | `result<T>`: a random element, or the error `"empty slice"` |

```c
import z::io;
import z::rand;

int c::main() {
    rand::Rng rng = rand::Rng::new(42);
    int die = (int)rng.range(1, 7);          // 1 to 6
    int cards[5] = {1, 2, 3, 4, 5};
    rand::shuffle(&rng, cards);
    io::println("{} {}", die, rand::choose(&rng, cards).unwrap());
    return 0;
}
```

## Platform modules

`z::os`, `z::env`, `z::process` and `z::dl` cover what programs usually reach for `#ifdef _WIN32`
for. Each function hides the platform difference itself: POSIX calls on Linux, macOS and the
BSDs, Win32 calls on Windows. Fallible operations return `result`, with the operating system's
error text.

### `z::os` — the running system

| API | Result |
|---|---|
| `name()` | `"linux"`, `"macos"`, `"windows"`, `"freebsd"`, `"openbsd"`, `"netbsd"`, `"android"`, `"emscripten"` or `"unknown"` |
| `family()`, `is_windows()` | `"windows"` or `"unix"`; `1` on Windows |
| `arch()` | `"x86_64"`, `"x86"`, `"aarch64"`, `"arm"`, `"riscv64"`, `"riscv32"`, `"powerpc64"`, `"wasm32"` or `"unknown"` |
| `cpu_count()`, `page_size()`, `pid()` | CPUs available (at least 1), memory page size, process id |
| `hostname()` | `result<char *>` (release with `z::free`) |
| `path_separator()`, `path_list_separator()`, `line_ending()` | `'/'` / `'\\'`, `':'` / `';'`, `"\n"` / `"\r\n"` |
| `exe_suffix()`, `dylib_prefix()`, `dylib_suffix()`, `dylib_name(base)` | `""` / `".exe"`, `"lib"` / `""`, `".so"` / `".dylib"` / `".dll"`; `dylib_name("m")` is `"libm.so"` on Linux |
| `enable_vt()` | lets Windows consoles interpret ANSI escape codes on stdout and stderr; `1` when one of them is a console that now does (always `1` elsewhere) |

### `z::env` — environment variables and user directories

| API | Result |
|---|---|
| `get(name)` | `option<const char *>`; the text belongs to the environment |
| `get_or(name, fallback)`, `has(name)` | the value or `fallback`; whether it is set |
| `set(name, value)`, `unset(name)` | `result<void>`; a name that is empty or contains `=` is an error |
| `vars()` | `vec::Vec<env::Var>` copy of every variable (`name`, `value`); release with `env::free_vars(&list)` |
| `home_dir()` | `result<char *>`: `HOME` on Unix; `USERPROFILE` or `HOMEDRIVE` + `HOMEPATH` on Windows |
| `config_dir()`, `cache_dir()` | `result<char *>`: XDG directories (`~/.config`, `~/.cache`), `~/Library/...` on macOS, `APPDATA` / `LOCALAPPDATA` on Windows |
| `temp_dir()` | `char *`: `TMPDIR` or `/tmp`; `GetTempPath` on Windows (`fs::temp_dir` creates a fresh directory in it) |
| `exe_path()` | `result<char *>`: absolute path of the running executable |

The returned `char *` strings are released with `z::free`. The current directory is
`fs::cwd()` / `fs::chdir(p)`.

### `z::process` — running programs

A program runs directly, not through a shell. Each argument reaches it exactly as given, so
values from users cannot inject shell commands. A program name without a `/` is looked up in
`PATH` (the child's `PATH`, if `env` changes it).

| API | Result |
|---|---|
| `run(program, ...args)` | `result<Output>`: runs with arguments (each formatted with `{}`), captures stdout and stderr, waits |
| `call(program, ...args)` | `result<ExitStatus>`: runs with inherited streams and waits |
| `which(program)` | `result<char *>`: the path `Command` would run (`PATH` search, `.exe` added on Windows); free with `z::free` |
| `Command::new(program)` | a builder, released with `cmd.free()` |
| `cmd.arg(a)`, `cmd.args(...)` | add arguments |
| `cmd.env(name, value)`, `cmd.env_remove(name)`, `cmd.env_clear()` | change the child's environment (the parent's is untouched) |
| `cmd.current_dir(path)` | the child's working directory |
| `cmd.set_stdin(m)`, `set_stdout(m)`, `set_stderr(m)` | `Stdio::STDIO_INHERIT`, `STDIO_PIPE` or `STDIO_NULL` |
| `cmd.input(data, n)` | bytes `output()` feeds to the child's stdin |
| `cmd.output()` | `result<Output>`: stdout and stderr captured, stdin from `input` (or the null device) |
| `cmd.status()` | `result<ExitStatus>`: streams inherited unless set otherwise |
| `cmd.spawn()` | `result<Child>`: starts without waiting |
| `child.write_stdin(data, n)`, `close_stdin()`, `read_stdout(buf, n)`, `read_stderr(buf, n)` | stream through pipes (`0` read bytes is end of file) |
| `child.wait()`, `child.wait_output(input, n)`, `child.kill()`, `child.id()` | finish, collect, terminate, process id |

`ExitStatus` has `code` (`-1` if a signal killed the process) and `signal`; `success()` is true for
exit code 0. `Output` has `status`, `out` and `errs` (`string::String`, so `import z::string;` to
use them), `success()` and `free()`.

`output()` and `wait_output()` feed stdin and drain stdout and stderr together, so a child that
writes a lot while its input is still being written cannot deadlock. A child that exits
without reading all its input is not an error. Writing to it never raises `SIGPIPE` in the
parent.

```c
import z::io;
import z::process;
import z::string;

int c::main() {
    process::Output head = process::run("git", "rev-parse", "--short", "HEAD").unwrap();
    defer head.free();
    if (head.success()) io::print("commit {}", head.out.cstr());

    process::Command sort = process::Command::new("sort");
    defer sort.free();
    sort.arg("-r");
    sort.input("b\na\nc\n", 6);
    process::Output sorted = sort.output().unwrap();
    defer sorted.free();
    io::print("{}", sorted.out.cstr());          // c b a, one per line
    return 0;
}
```

### `z::dl` — loading shared libraries

| API | Result |
|---|---|
| `Library::open(path)` | `result<Library>`: a file name (searched like the system loader does) or a path |
| `Library::open_name(base)` | the platform's name for `base`: `"m"` tries `libm.so` then `libm.so.6`, `libm.dylib`, `m.dll` |
| `Library::open_self()` | the running program and the libraries it has loaded |
| `lib.sym(name)`, `lib.has(name)` | `result<void *>`; whether it exists |
| `dl::get<T>(&lib, name)` | `result<T>`: the symbol converted to the (function) pointer type `T` |
| `lib.close()` | unloads it; pointers from it become invalid |

```c
import z::io;
import z::dl;

int c::main() {
    dl::Library m = dl::Library::open_name("m").unwrap();
    defer m.close();
    double (*cosine)(double) = dl::get<double (*)(double)>(&m, "cos").unwrap();
    io::println("{}", cosine(0.0));               // 1
    return 0;
}
```

Error messages from `z::dl` stay valid until the next `z::dl` call on the same thread.

### `z::regex` — regular expressions

`Regex::compile` builds a program for a Pike VM: matching is linear in the text, so patterns like
`(a*)*b` can't blow up. Matches are leftmost, preferring earlier alternatives and greedy repeats
(Perl/RE2 semantics). Matching works on bytes; UTF-8 passes through, but `.` and classes match one
byte.

| Syntax | Meaning |
|---|---|
| `.` `[abc]` `[^a-z]` `[[:alpha:]]` | any byte but `\n`; classes |
| `\d \D \w \W \s \S` | digit, word and space classes (also inside `[...]`) |
| `\n \t \r \f \v \0 \xHH \.` | escapes |
| `^ $ \A \z \b \B` | line/text anchors, word boundary |
| `x\|y` `(x)` `(?:x)` `(?<name>x)` | alternation, capturing, non-capturing and named groups |
| `* + ? {n} {n,} {n,m}` | repeats; add `?` for lazy |
| `(?ims)` `(?i:x)` | case-insensitive, multiline `^`/`$`, `.` matches `\n` |

| API | Result |
|---|---|
| `Regex::compile(p)`, `Regex::compile_with(p, flags)` | `result<Regex>`; errors say what and where (`missing ')' at offset 1`) |
| `re.is_match(t)`, `re.find(t)`, `re.find_at(t, from)` | `bool`; `option<Match>`: fields `start`, `end`, `text` (the matched `str`) |
| `re.captures(t)`, `re.captures_at(t, from)` | `option<Captures>`: `get(i)`, `name(n)`, `text_of(i)`, `len()`; call `free()` |
| `re.find_all(t)`, `re.captures_all(t)` | iterators for `for`-`in`; empty matches never repeat at one position |
| `re.split(t)` | iterator over the `str` pieces between matches |
| `re.replace(t, rep)`, `re.replace_all(t, rep)` | a new `String`; `rep` may use `$1`, `${name}`, `$$` |
| `re.group_count()`, `re.group_index(name)` | number of groups; a group's number or -1 |
| `regex::escape(t)` | a `String` that matches `t` literally |
| `re.free()` | releases the program |

```c
import z::io;
import z::regex;

int c::main() {
    regex::Regex date = regex::Regex::compile("(?<m>\\d\\d)/(\\d\\d)/(?<y>\\d{4})").unwrap();
    defer date.free();
    for (regex::Match m in date.find_all("01/02/2020, 11/12/2021")) io::println("at {}", m.start);
    regex::Regex comma = regex::Regex::compile("\\s*,\\s*").unwrap();
    defer comma.free();
    for (str piece in comma.split("a , b,c")) io::println("'{}'", piece);   // 'a' 'b' 'c'
    return 0;
}
```

The older `z::match(pattern, text)` / `match(pattern, text, &length)` (match offset or -1) still
works and now uses the same engine.

### `z::thread` — threads and synchronization

`thread::spawn(body)` runs a closure (or `fn<void()>` value) on a new thread. The closure is
copied to the heap and freed when the thread ends; there is no `fn` boxing or virtual call, since
`spawn` is generic over the closure's own type. Captures by reference (and large values, which
closures capture by pointer) still point into the spawning frame, so join before it returns.

| API | Result |
|---|---|
| `thread::spawn(body)` | `result<Thread>`; then `t.join()` or `t.detach()` exactly once |
| `thread::spawn_raw(entry, arg)` | the same for a C-style `entry(void *)` |
| `thread::parallel_for(n, body)` | calls `body(i)` for `i` in `[0, n)` split across `os::cpu_count()` threads |
| `thread::yield_now()`, `thread::sleep(d)` | give up the time slice; sleep for a `time::Duration` |
| `Mutex::new()` | `lock()`, `try_lock()`, `unlock()`, `free()`; not recursive |
| `CondVar::new()` | `wait(&mu)`, `wait_for(&mu, d)` (false on timeout, monotonic clock), `signal()`, `broadcast()`, `free()` |
| `RwLock::new()` | `read()`/`unlock_read()`, `write()`/`unlock_write()`, `free()` |
| `Once` (zeroed, e.g. a global) | `call(f)` runs `f` once across all threads; `done()` |
| `WaitGroup::new()` | `add(n)`, `done()`, `wait()`, `free()` |
| `Channel<T>::new(cap)` | FIFO; `cap` 0 is unbounded. `send(v)` (false once closed), `recv()`/`try_recv()` (`option<T>`), `close()`, `len()`, `free()`; `for (T x in &ch)` receives until closed and empty |

```c
import z::io;
import z::thread;

result<int> run() {
    thread::Channel<int> ch = thread::Channel<int>::new(4);
    thread::Thread producer = thread::spawn(fn[&ch]() {
        for (int i = 1; i <= 3; i++) ch.send(i * i);
        ch.close();
    }).unwrap();
    for (int x in &ch) io::println("{}", x);   // 1 4 9
    producer.join();
    ch.free();

    thread::Mutex mu = thread::Mutex::new();
    long total = 0;
    thread::parallel_for(1000, fn[&mu, &total](size_t i) {
        mu.lock();
        defer mu.unlock();
        total += (long)i;
    });
    io::println("{}", total);                  // 499500
    mu.free();
    return ok(0);
}

int c::main() { return run().unwrap(); }
```

Locks, condition variables and channels must not be copied once in use; share them by pointer or
`&` capture. For lock-free counters and flags use [`z::atomic`](#zatomic--atomic-values). Threads
use pthreads on Unix and Win32 threads, SRW locks and condition variables on Windows.

## C library modules

`z::cstdio`, `z::cstdlib`, `z::cstring` and `z::cctype` are generated by
[bindgen](./c-interop.md#bindgen) from `stdio.h`, `stdlib.h`, `string.h` and `ctype.h`. They expose
the C functions, typedefs and globals under a Z module name:

```c
import z::cstdio;

int c::main() {
    cstdio::fprintf(cstdio::stderr, "warning: %d\n", 3);
    cstdio::FILE *f = cstdio::fopen("out.txt", "w");
    if (f) cstdio::fclose(f);
    cstdio::remove("out.txt");
    return 0;
}
```

## Notes

- See [`z::regex`](#zregex--regular-expressions) for regular expressions.
