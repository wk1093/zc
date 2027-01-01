# Serialization

Z serializes values with runtime type information, the same descriptors that power
[typed variadics](./variadics.md). There is no code generation: `json::encode(user)` receives
`user` as a typed pack argument, walks its fields through `z::reflect` and writes text.

The standard library ships four formats on top of one shared model:

| Module | Format | Encode | Decode |
|---|---|---|---|
| `z::json` | JSON (RFC 8259) | `encode(v)`, `encode_pretty(v)` | `decode(text, &v)` |
| `z::toml` | TOML 1.0 | `encode(v)` | `decode(text, &v)` |
| `z::yaml` | YAML 1.2 (block and flow subset) | `encode(v)` | `decode(text, &v)` |
| `z::msgpack` | MessagePack | `encode(&len, v)` | `decode(data, len, &v)` |

All of them convert values to and from a `z::serial::Node` tree, so writing another format
means writing a node reader and writer (see [Custom formats](#custom-formats)).

## Example

```c
import z;
import z::io;
import z::reflect;
import z::serial;
import z::json;

enum class Role { Guest, Admin };

struct User {
    int id        `json:"id"`;
    char *name    `json:"name"`;
    char *token   `json:"-"`;
    char *email   `json:"email,omitempty"`;
    Role role     `json:"role"`;
    int scores[3] `json:"scores"`;
};

int c::main() {
    User u = {7, "ada", "s3cret", null, Role::Admin, {90, 85, 77}};
    char *text = json::encode(u);
    io::printf("%s\n", text);   // {"id":7,"name":"ada","role":"Admin","scores":[90,85,77]}
    z::free(text);

    User back = {};
    if (!json::decode("{\"id\": 8, \"name\": \"bob\", \"role\": \"Guest\"}", &back)) {
        io::printf("error: %s\n", serial::last_error());
        return 1;
    }
    io::println("{} {} {}", back.id, back.name, back.role);   // 8 bob Guest
    return 0;
}
```

## Field tags

A struct member may end with a backtick-quoted tag:

```c
struct Config {
    char *host     `json:"host" toml:"hostname" yaml:"host"`;
    int port       `json:"port,omitempty"`;
    char *password `json:"-" toml:"-" yaml:"-"`;
    unsigned debug : 1 `json:"debug"`;
};
```

- The tag text is literal: there are no escape sequences, and it must fit on one line.
- By convention a tag is a list of space-separated `key:"value"` pairs (Go's convention). Each
  format reads its own key: `json`, `toml`, `yaml` or `msgpack`.
- A value is `name[,option...]`:
  - `name` is the key used in the output. When it is empty (`json:",omitempty"`) or the tag has
    no entry for the format, the field name is used.
  - `-` alone skips the field entirely, both when encoding and decoding.
  - `omitempty` leaves the field out when it holds its zero value (all bytes zero, a null pointer,
    or an empty slice/`Vec`).
- Other keys are free for your own code. Read them with `reflect::tag`, `reflect::tag_option`
  and `reflect::tag_lookup` (see [Variadics](./variadics.md#field-tags)).
- Tags are exported with the struct in `.sym` metadata, so types from other modules and
  libraries keep their tags. They also work on members of generic structs.
- The text passes through the C preprocessor with the rest of the file, so avoid a lone `'` and
  `//` inside a tag.

## Type mapping

| Z type | Node | Notes |
|---|---|---|
| `bool` | bool | |
| integers, `char` | int | unsigned values keep their full range |
| `float`, `double` | float | NaN and infinities are `null` in JSON |
| `enum` / `enum class` | string | the enumerator name; an unnamed value is written as an int. Decoding accepts names or integers |
| `char *`, `const char *` | string | a null pointer is `null` |
| `char[N]` | string | up to the first NUL; decoding copies, and a string that does not fit is an error |
| `char[:]` slice | string | |
| other pointers | the pointee | null is `null`; decoding allocates the pointee with `z::calloc` |
| arrays `T[N]` | array | decoding accepts at most `N` elements |
| slices `T[:]`, `Vec<T>` | array | decoding allocates the storage with `z::calloc` |
| tuples | array | |
| structs | object | fields in declaration order; anonymous struct members are inlined; bitfields are supported |
| unions, functions, `void *`, opaque types | — | an error |

Decoding rules:
- Unknown keys are ignored. Missing keys leave the destination field unchanged, so initialize
  defaults first.
- Keys match the serialized name exactly, or otherwise case-insensitively.
- Integers are range-checked against the destination type (see [Errors](#errors)).
- Ints convert to floats, and floats with no fractional part convert to ints. A one-character
  string decodes into a `char`.
- Strings, pointers, slices and vectors are allocated with `z::malloc`/`z::calloc` and owned by
  the caller.

Encoding fails on values nested more than 256 levels deep, which usually means a pointer cycle.

## Errors

Every function returns null or 0 on failure. `serial::last_error()` then describes the problem,
prefixed with the path to the offending value:

```
role: `Boss` is not an enumerator of `demo::main::Role`
servers[1].port: 70000 is out of range for `unsigned short`
json: expected `,` or `}` in object at line 3, column 9
toml: duplicate key on line 2
decoding needs a pointer to the destination (`decode(text, &value)`)
```

The error is stored per process, not per thread.

## Formats

### `z::json`

| Function | |
|---|---|
| `char *encode(v)` | compact text, or null on error (free with `z::free`) |
| `char *encode_pretty(v)` | two-space indentation |
| `int decode(const char *text, &v)` | 1 on success |
| `serial::Node *parse(text)` / `parse_n(text, len)` | the node tree, or null |
| `char *write(const serial::Node *n, int indent)` | text of a node tree |

The parser accepts any JSON value at the top level, all escapes including surrogate pairs in
`\u`, rejects duplicate keys, and reports errors with line and column. Floats are written in their shortest form that
reads back exactly, and always contain a `.` or exponent.

### `z::toml`

| Function | |
|---|---|
| `char *encode(v)` | the value must be a struct (a TOML document is a table) |
| `int decode(const char *text, &v)` | |
| `parse(text)` / `parse_n(text, len)` / `write(n)` | node level |

- Written documents list scalar keys first, then `[table]` sections for nested structs, then
  `[[array]]` sections for arrays of structs. Null values are omitted, because TOML has no null.
- The parser handles basic, literal and multi-line strings, dotted and quoted keys, inline
  tables, arrays, `[table]` and `[[array]]` headers, `inf`/`nan`, and integers with `_`, `0x`,
  `0o` and `0b`.
- Dates and times are kept as strings.

### `z::yaml`

| Function | |
|---|---|
| `char *encode(v)` | block style |
| `int decode(const char *text, &v)` | |
| `parse(text)` / `parse_n(text, len)` / `write(n)` | node level |

The parser supports the subset used by configuration files:
- block mappings and sequences, including `- key: value` items;
- flow collections (`[1, 2]`, `{a: 1}`), which may span lines;
- plain, single-quoted and double-quoted scalars;
- `|` and `>` block scalars with `-`/`+` chomping;
- comments, and `---`/`...` document markers.

Scalars follow the YAML 1.2 core schema: `null`/`~`, `true`/`false`, integers, floats, and
otherwise strings. Anchors, aliases, explicit tags and multiple documents are reported as errors
rather than misread.

### `z::msgpack`

| Function | |
|---|---|
| `unsigned char *encode(size_t *len, v)` | bytes, with the length in `*len` |
| `int decode(const void *data, size_t len, &v)` | |
| `parse(data, len)` / `write(n, &len)` | node level |

Encoding uses the smallest representation for each value. When decoding, `bin` data reads as a
string, integer map keys are converted to strings, and `ext` types are an error.

## `z::serial`

### Nodes

```c
struct Node {
    int kind;          // serial::SERIAL_NULL, _BOOL, _INT, _FLOAT, _STRING, _ARRAY, _OBJECT
    int is_unsigned;   // SERIAL_INT: `i` holds an unsigned value
    int b;             // SERIAL_BOOL
    long long i;       // SERIAL_INT
    double f;          // SERIAL_FLOAT
    char *s;           // SERIAL_STRING, NUL-terminated
    size_t len;        // SERIAL_STRING length in bytes
    Node **items;      // SERIAL_ARRAY / SERIAL_OBJECT values
    char **keys;       // SERIAL_OBJECT keys, parallel to items
    size_t count;
    size_t cap;
};
```

| Function | |
|---|---|
| `new_null()`, `new_bool(b)`, `new_int(i)`, `new_uint(u)`, `new_float(f)` | scalars |
| `new_string(s)`, `new_string_n(s, len)` | copies the text |
| `new_array()`, `new_object()` | empty containers |
| `n->push(child)` | appends to an array |
| `n->set(key, child)` | adds or replaces an object key |
| `n->get(key)`, `n->at(i)`, `n->key(i)`, `n->len()` | lookup (null when missing) |
| `n->is_null()`, `as_bool()`, `as_int()`, `as_float()`, `as_str()` | scalar access with conversion |
| `n->free()` | frees the node and its children |

Building a document by hand:

```c
serial::Node *doc = serial::new_object();
doc->set("name", serial::new_string("zc"));
serial::Node *tags = serial::new_array();
tags->push(serial::new_string("compiler"));
doc->set("tags", tags);
char *text = json::write(doc, 2);
doc->free();
```

### Values and nodes

| Function | |
|---|---|
| `Node *value(tagkey, v)` | converts a value, naming fields by the tag key (`"json"`, or null for field names) |
| `Node *to_node(reflect::Any v, tagkey)` | the same for an `Any` |
| `int assign(n, tagkey, &v)` | fills `v` from a node |
| `int from_node(n, reflect::Any target, tagkey)` | the same for an `Any` |
| `last_error()`, `clear_error()`, `fail(fmt, ...)` | error state; `fail` formats like `io::print`, prefixes the current path and returns 0 |

### Custom formats

A format only has to translate between bytes and nodes:

```c
ns myapp::ini;
import z::reflect;
import z::serial;

char *encode(...args) {
    serial::Node *n = serial::to_node(args.at(0), "ini");    // fields named by `ini:"..."` tags
    if (!n) return null;
    char *text = write(n);                                    // your writer
    n->free();
    return text;
}

int decode(const char *text, ...args) {
    reflect::Any target;
    if (!serial::target_of(args, &target)) return 0;         // checks for `&value`
    serial::Node *n = parse(text);                            // your parser; call serial::fail on errors
    if (!n) return 0;
    int ok = serial::from_node(n, target, "ini");
    n->free();
    return ok;
}
```

`serial` also exports the helpers the built-in text formats share:
- `format_float(f, buf, size)` writes the shortest form that reads back exactly;
- `utf8_encode(codepoint, out)`;
- `parse_integer(text, n, underscores, &out, &is_unsigned)` handles a sign, `0x`/`0o`/`0b` and
  optional `_` separators, and detects overflow.
