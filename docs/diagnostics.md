# Diagnostics

`zc` reports errors from three stages:

1. **parsing** (syntax, namespaces, imports, macros, `cdep` headers);
2. **type checking and lowering** in the typed front end;
3. the **C preprocessor** (`#if`/`#error`) and the **linker**.

## Syntax errors

Syntax errors use a rustc-style layout. The source line is shown with the offending token
underlined, the message says what was expected and what was found, and a missing `;`, `)`, `]`,
`}` or `,` at a line break gets a `help:` marker where it belongs:

```
error: expected `;`, found keyword `return`
 --> src/main.z:2:18
  |
2 |     int x = 1 + 2
  |                  ^ help: add `;` here
3 |     return x;
  |     ------ unexpected token

error: could not compile `app` due to 1 previous error
```

```
error: expected `)`, found `;`
 --> src/main.z:2:13
  |
2 |     foo(1, 2;
  |             ^ expected `)`
```

```
error: could not load metadata for import 'nosuch'
 --> src/main.z:1:1
  |
1 | import nosuch;
  | ^^^^^^
```

Severities are `error`, `warning`, `note` and `help`.

## Type errors

The typed front end checks every function body, on both backends. It keeps going after an error, so one build reports every type error
in a file, up to 50. Each error has labels on the relevant spans, notes that point at related
declarations (also in other files), and suggestions for misspelled names:

```
error: mismatched types
  --> ./src/main.z:13:12
   |
12 | char *name_of(Point *p) {
   | ---- expected `char *` because of return type
13 |     return p->x;
   |            ^^^^ expected `char *`, found `int`

error: `add` takes 2 arguments, but 3 were given
  --> ./src/main.z:19:17
   |
19 |     int total = add(p.x, 2, 3);
   |                 ^^^         - unexpected argument
   |                 |
   |                 expected 2 arguments
   |
note: `add` is declared here
 --> ./src/main.z:8:5
  |
8 | int add(int a, int b) {
  |     ^^^

error: mismatched types
  --> ./src/main.z:24:9
   |
24 |     add("hello", 1);
   |     --- ^^^^^^^ expected `int`, found `char *`
   |     |
   |     arguments to this function are incorrect
   |
note: parameter `a` of `add` is declared here
 --> ./src/main.z:8:13
  |
8 | int add(int a, int b) {
  |             ^

error: use of undeclared identifier `cout`
  --> ./src/main.z:22:17
   |
22 |     io::println("{}", cout);
   |                 ^^^^ not found in this scope
   |
   = help: a similar name exists: `count`

error: unknown type name `Pont`
  --> ./src/main.z:25:5
   |
25 |     Pont r;
   |     ^^^^ not found in this scope
   |
   = help: a type with a similar name exists: `Point`

error: could not compile `app` due to 5 previous errors
```

Unknown members get the same treatment (`help: a member with a similar name exists: `x``, or the
list of available fields), and a call that matches no overload lists the candidates.

Constructs the compiler does not support (inline assembly, `_Generic`, `_Atomic`, `_Complex`) are reported as errors at their source location. In a
C header, they are only reported if a `static inline` function that uses them is called.

A missing `cdep` header points at the `cdep` line:

```
error: C header `nosuch.h` not found (add its directory to include_dirs)
 --> ./src/main.z:2:6
  |
2 | cdep "nosuch.h";
  |      ^^^^^^^^^^
```

Preprocessor errors (`#error`) and linker errors keep GCC/Clang formatting.

## Color

Diagnostics are colored when standard error is a terminal.

| Variable | Effect |
|---|---|
| `NO_COLOR` (non-empty) | disable color |
| `CLICOLOR_FORCE` (non-empty and not `0`) | force color, even when piped (takes precedence over `NO_COLOR`) |

## Inspecting generated code

`--emit-zir` and `--emit-llvm` keep the intermediate ZIR and LLVM IR in `build/obj/`. The `c`
backend keeps its generated C in `build/obj/<module>.zir.c`, and `zc translate <file.z>` prints
it for a single file. The [language server](./tooling.md) reports the same
diagnostics in the editor.
