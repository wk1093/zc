# ABI

This document describes the binary interface of Z code: how names are mangled, how
functions are called, and how typed variadic packs are laid out in memory. It is the
contract between `zc`, the standard library (`zstd`) and anything that links against Z
objects.

The Z ABI has two layers:

1. **Calling convention.** Every function, Z or `c::`, has an entry point using the
   platform's C convention for its fixed parameters and return value. Z code can call C,
   and C can call Z, with no shims. The supported targets are listed in [Targets](#targets).
2. **Z extensions.** These sit on top of the C convention:
   - [mangled names](#name-mangling), which make namespaces and overloading work;
   - [typed variadic packs](#typed-variadic-packs), which replace C's `va_list` for
     Z-to-Z calls.

   A pack is an ordinary 16-byte struct argument, so the extensions never change how a
   register or stack slot is used.

## Internal calls

With the native backend at `-O3` on x86-64, direct calls to a function whose `.fast` entry
is known can use the callee's register clobber mask instead of assuming every
caller-saved register is lost (interprocedural register allocation, or IPRA). Functions
are generated callees first, so most callers see a finished mask. Indirect calls, calls
into other projects, and recursive edges without a completed callee summary use the
normal ABI clobbers.

Eligible functions get a `.fast` entry with its own convention. Function pointers always
name the C-ABI entry. When the two conventions agree, `.fast` is an alias of the C
symbol; otherwise the C symbol is a separate wrapper body. The linker can discard either
entry when it is unreferenced. The `.fast` convention differs from the C ABI as follows:

- **Arguments.** System V passes up to seven integer arguments (`rdi, rsi, rdx, rcx, r8,
  r9, r10`) and fourteen floating-point arguments (`xmm0`-`xmm13`). Win64 passes five
  integer arguments (`rcx, rdx, r8, r9, r10`) and four floating-point arguments
  (`xmm0`-`xmm3`), assigned independently rather than by slot, and reserves no shadow
  space.
- **Return values.** Aggregates up to 56 bytes (40 on Win64) return in registers rather
  than through a hidden `sret` pointer.
- **By-value aggregates.** A callee that never writes to a large by-value aggregate
  receives the caller's object by reference, and the caller copies only when the callee
  could observe a change to the original.
- **Register placement.** A callee whose callers are all generated after it may move its
  parameters into the registers its allocator prefers. It still uses only caller-saved
  registers, so no prologue moves are needed.
- **Frames and tail calls.** Leaves that never address their frame skip the `rbp` frame.
  Calls in tail position become jumps when nothing in the caller's frame is reachable
  (System V only).

On AArch64 (AAPCS64 and Apple arm64), `-O3` works the same way within a module. The
clobber masks are computed from the encoded instructions, and `.fast` entries have these
differences from the C ABI:

- They pass twelve integer arguments (`x0`-`x7`, `x9`-`x12`) and 22 floating-point
  arguments (`v0`-`v7`, `v16`-`v29`).
- They return aggregates up to 64 bytes in `x0`-`x7` instead of through `x8`.
- They pass by-value aggregates of 17-32 bytes in up to four integer registers.
- They take large read-only aggregates by reference.

Leaves that need no stack skip the `x29`/`x30` frame, and tail calls become `b`. AArch64
neither adjusts parameter registers to the callee's allocation nor makes cross-module
fast calls.

On x86-64 ELF targets, setting `ZC_XMOD=1` extends these entries across the modules of one project. Each object
compiled at `-O3` writes a `.ipra` file next to it, listing each exported function that
has a fast entry with its clobber mask and read-only parameters. Importers load the
`.ipra` files of their imports before code generation. An exported function's `.fast`
entry is a hidden symbol: it never goes through the PLT or symbol interposition, and it
never leaves the linked binary or shared object. Its register placement is fixed,
because other modules depend on it. Changing a `.ipra` file rebuilds importers the same
way an interface change does. This is off by default. Importers must wait for their imports' code generation rather than only their `.sym` files, which made a clean `-O3` self-build about 60% slower in wall time. It saved no measurable run time, because most exported functions call into libc or other projects and so clobber every register anyway.

The native optimizer can also specialize a direct call with a constant integer argument
when removing the unused paths makes the clone at most half the size in ZIR. Only one
such clone is kept per callee. None of these optimizations change the public ABI.

The LLVM backend also uses `.fast` entries at `-O3`, on every target. Each non-variadic
local function gets an internal `fastcc` `.fast` entry for direct calls. When its address
is taken, the C-ABI symbol becomes a wrapper around it for function pointers. Arguments
and return values use the C assignment. Returning aggregates of up to 32 bytes in
registers was measured slower than `sret`, which lets the callee build the result in the
caller's object. IPRA (`-enable-ipra`) is enabled only for
x86-64 targets, because LLVM 23 crashes when emitting an unused internal function with
IPRA on AArch64, RISC-V and Apple arm64.

## Name mangling

Every non-`static` declaration in a Z namespace is exported under a mangled symbol. `c::`
declarations keep their plain C name and are not mangled (see [C Interop](./c-interop.md)).

```text
symbol     := "_Z" entity
entity     := function | struct | global | typedef
function   := ns? "F" name ret? "P" type* "E"     ; ret omitted for void
struct     := ns? "S" name ("member")* "E"         ; members only in .sym STRUCT records
global     := ns? "G" name type "E"
typedef    := ns? "D" name type "E"
ns         := "N" (len ident)+ "_"                 ; e.g. N1z2io_  =  z::io
            | "N_"                                 ; same namespace as the previous one
name       := len ident                            ; len is decimal, e.g. 5print
member     := type len ident                       ; struct field: type then name
```

Type codes:

| Code | Type | Code | Type |
|---|---|---|---|
| `v` | `void` | `K` *t* | `const` *t* |
| `b` | `bool` / `_Bool` | `V` *t* | `volatile` *t* |
| `c` | `char` | `U` *t* | `unsigned` *t* (e.g. `Ui`) |
| `a` | `signed char` | `Q` *t* | pointer to *t* (arrays decay to `Q` in parameters) |
| `s` | `short` | `A` *t* | array of unknown size (struct members, globals) |
| `i` | `int` | `B` *n* *t* | array of *n* elements (struct members, globals: `int g[2][3]` is `B2B3i`) |
| `l` | `long` | `R` *t* | `result<t>` |
| `x` | `long long` | `O` *t* | `option<t>` |
| `n` | `__int128` | `T` *ns*? `S` *name* | Z struct/union, e.g. `TN1z7reflect_S3Any` |
| `f` | `float` | `T` *name* | unqualified user type |
| `d` | `double` | `Y` `N` *name* | C type (`c::size_t` → `YN6size_t`, `c::enum_Color` → `YN10enum_Color`) |
| `g` | `long double` | `F` *ret* `P` *params* | function type |
| `j` | `va_list` | `z` | C `...` |
| | | `W` *t*... `E` | tuple, e.g. `(int, char *)` → `WiQcE` |
| | | `L` *t* | slice `t[:]`, e.g. `const int[:]` → `LKi` |

`restrict` is not encoded. Examples:

| Declaration | Symbol |
|---|---|
| `ns z::io; void print(int)` | `_ZN1z2io_F5printPiE` |
| `ns z::io; void print(FILE *, unsigned int)` | `_ZN1z2io_F5printPQYN4FILEUiE` |
| `ns z::reflect; int same(const TypeInfo *, const TypeInfo *)` | `_ZN1z7reflect_F4sameiPQKTN_S8TypeInfoQKTN_S8TypeInfoE` |
| `ns tv::shapes; void log(const char *, const char *, ...args)` | `_ZN2tv6shapes_F3logPQKcQKcTN1z7reflect_S4ArgsE` |

Within one symbol, `N_` repeats the most recent namespace. That is why the second
`TypeInfo` above is `TN_S8TypeInfo`.

The CLI converts in both directions:

```sh
zc mangle a::b::f                                  # _ZN1a1b_F1fPE
zc demangle _ZN1z7reflect_F4sameiPQKTN_S8TypeInfoQKTN_S8TypeInfoE
```

At run time, `z::reflect::demangle` does the same for symbols and for bare type codes (see
[Variadics](./variadics.md#mangled-names)).

## Calling convention

### Fixed parameters

Z functions use exactly the C calling convention of the target, including:
- struct classification and splitting;
- `byval` and `sret`;
- small integer sign/zero extension;
- floating-point aggregates (HFAs).

A Z function and the equivalent C prototype are interchangeable at the binary level. Only the
symbol name differs.

The LLVM backend implements each convention itself, because LLVM IR does not lower C
aggregates for you. The `native` backend uses the same classification (`src/zir_abi.z`) and
assigns registers and stack slots itself. The `c` backend inherits the convention from the C
compiler.

### Targets

| Target | Triples (examples) | Convention | `long double` |
|---|---|---|---|
| x86-64 System V | `x86_64-linux-gnu`, `x86_64-apple-macos`, `x86_64-unknown-freebsd` | SysV AMD64: INTEGER/SSE/MEMORY classes, `byval` for MEMORY | x87 80-bit |
| x86-64 Windows | `x86_64-w64-mingw32`, `x86_64-pc-windows-msvc` | Win64: aggregates of 1/2/4/8 bytes in a register, everything else by reference; `__int128` returned in XMM0 | 80-bit (mingw, by reference) / `double` (msvc) |
| AArch64 ELF | `aarch64-linux-gnu`, `aarch64-unknown-freebsd` | AAPCS64: HFAs in v0–v7, ≤16-byte aggregates in x-registers, larger by reference | IEEE quad (`fp128`) |
| AArch64 Apple | `arm64-apple-macos`, `aarch64-apple-ios` | Apple arm64: AAPCS64 plus caller-side extension of small integers; variadic arguments always on the stack | `double` |
| RISC-V 64 | `riscv64-linux-gnu` | LP64D: hardware floating-point convention with struct flattening, 8 GPR + 8 FPR argument registers | IEEE quad (`fp128`) |
| i386 System V | `i686-linux-gnu` | cdecl: everything on the stack; aggregates `byval` (align 4), aggregate returns through a hidden pointer | x87 80-bit (12 bytes, align 4) |
| 32-bit ARM | `armv7-linux-gnueabihf`, `arm-linux-gnueabi` | AAPCS (VFP variant for `hf` triples): HFAs in s/d registers (not for variadic calls), other aggregates as `[N x i32]`/`[N x i64]`, > 64 bytes `byval`; aggregates ≤ 4 bytes returned in r0 | `double` |
| wasm32 | `wasm32-wasi` | WebAssembly C ABI: single-element structs as their scalar, other aggregates by reference (`byval`/`sret`); variadic aggregates passed indirectly | IEEE quad (`fp128`) |

The target comes from `--triple=<triple>` or `[build] triple = ...` (default: the host). See
[Build System](./build-system.md#cross-compiling).

With `backend = "llvm"`, any other target is rejected with a diagnostic that suggests
`backend = "c"`. `backend = "native"` supports the 64-bit x86-64 and AArch64 targets (not RISC-V
or the 32-bit targets yet).

On 32-bit targets (i386, ARM, wasm32, riscv32) pointers, `long` and `size_t` are 4 bytes, and
ZIR's pointer-sized integer (`PTRADD` offsets, pointer/integer casts) is `i32`. On i386 `double`
and `long long` are 4-byte aligned inside structs, as in the System V i386 ABI.
Big-endian targets are not supported.
The C backends work wherever a C compiler exists.

`va_arg` is lowered per target, following the target's `va_list` layout:
- SysV uses the register save area;
- AAPCS64 uses the `__gr_offs`/`__vr_offs` structure;
- Apple arm64, Win64 and RISC-V use a plain pointer to 8-byte stack slots;
- i386, ARM and wasm32 use a plain pointer to 4-byte slots (ARM aligns 8-byte values to 8;
  wasm32 reads aggregates through a pointer).

`va_arg` of aggregates and of `long double` is not supported by the LLVM and `c` backends.

The conventions are checked against the system C compiler by `test/c-abi`. That test calls
in both directions with:
- small, odd-sized, floating-point and mixed structs;
- HFAs;
- `long double`;
- bitfields;
- C variadics.

The test runs natively and under qemu/wine:

```sh
test/c-abi/run.sh build/zc x86_64-linux-gnu gcc
test/c-abi/run.sh build/zc aarch64-linux-gnu aarch64-linux-gnu-gcc "qemu-aarch64 -L /usr/aarch64-linux-gnu"
test/c-abi/run.sh build/zc x86_64-w64-mingw32 x86_64-w64-mingw32-gcc wine
test/c-abi/run.sh build/zc riscv64-linux-gnu riscv64-linux-gnu-gcc "qemu-riscv64 -L <sysroot>"
test/c-abi/run.sh build/zc i686-linux-gnu clang        # needs 32-bit glibc (lib32-glibc / gcc-multilib)
BACKEND=c test/c-abi/run.sh ...      # same checks through the ZIR -> C backend
BACKEND=native test/c-abi/run.sh ... # same checks through the native backend
```

## Typed variadic packs

A Z function may end its parameter list with `...name` (see [Variadics](./variadics.md)):

```c
void log(const char *level, const char *fmt, ...args);
```

At the ABI level, `...args` is one ordinary trailing parameter of type `z::reflect::Args`.
It is mangled as `TN1z7reflect_S4Args`, so the function above is
`_ZN..._F3logPQKcQKcTN1z7reflect_S4ArgsE`. It is passed like any other 16-byte struct of
two pointers under the target's C convention. A pack-taking function can therefore be
called from C by building an `Args` by hand.

### Layouts

These structs are defined in `zstd/src/reflect.z`, and the compiler emits them byte for
byte. Offsets are for 64-bit targets; on 32-bit targets every pointer and `size_t` is 4 bytes
(`Args` and `Any` are 8 bytes, `TypeInfo` 28 and `Field` 20), and an enumerator's value in
`Field.offset` is its low 32 bits (`z::reflect` sign- or zero-extends it by the enum's type).

```c
struct Args {               // 16 bytes
    const Any *items;       // 0   array of `count` entries
    size_t count;           // 8
};

struct Any {                // 16 bytes
    const TypeInfo *type;   // 0
    void *data;             // 8   points at the value
};

struct TypeInfo {           // 56 bytes
    const char *name;       // 0   Z type code ("i", "QKc", "TN1z4main_S5Point")
    const char *display;    // 8   readable spelling ("int", "const char *")
    size_t size;            // 16  0 for void, functions and opaque types
    unsigned int align;     // 24
    unsigned int kind;      // 28  Z_KIND_*
    unsigned int flags;     // 32  Z_FLAG_*
    unsigned int count;     // 36  fields, enumerators, parameters or array length
    const TypeInfo *elem;   // 40  pointee, element, return or enum integer type
    const Field *fields;    // 48  members, enumerators or parameters
};

struct Field {              // 40 bytes
    const char *name;       // 0
    const TypeInfo *type;   // 8   null for enumerators
    size_t offset;          // 16  byte offset; the value for enumerators
    unsigned int bit_offset;// 24
    unsigned int bit_width; // 28  0 unless a bitfield
    const char *tag;        // 32  the member's `...` tag text, or null
};
```

`kind` values:

| Value | Kind | `elem` | `fields` / `count` |
|---|---|---|---|
| 0 | `Z_KIND_VOID` | | |
| 1 | `Z_KIND_BOOL` | | |
| 2 | `Z_KIND_INT` | | |
| 3 | `Z_KIND_UINT` | | |
| 4 | `Z_KIND_FLOAT` | | |
| 5 | `Z_KIND_POINTER` | pointee | |
| 6 | `Z_KIND_ARRAY` | element | — / length |
| 7 | `Z_KIND_STRUCT` | | members |
| 8 | `Z_KIND_UNION` | | members |
| 9 | `Z_KIND_ENUM` | underlying integer | enumerators (`offset` = value) |
| 10 | `Z_KIND_FUNCTION` | return type | parameters |
| 11 | `Z_KIND_OPAQUE` | | |

`flags` bits:

| Bit | Flag | Meaning |
|---|---|---|
| 1 | `Z_FLAG_CONST` | `const`-qualified |
| 2 | `Z_FLAG_VOLATILE` | `volatile`-qualified |
| 4 | `Z_FLAG_CHAR` | plain `char` (so formatters print a character, not a number) |
| 8 | `Z_FLAG_C_TYPE` | a C type (`Y` code) rather than a Z type |
| 16 | `Z_FLAG_VARIADIC` | function type taking C `...` |
| 32 | `Z_FLAG_SHALLOW` | reserved: a record described without `fields`. The current compiler never sets it |
| 64 | `Z_FLAG_TUPLE` | tuple (a `Z_KIND_STRUCT` whose members are named `0`, `1`, ...) |
| 128 | `Z_FLAG_SLICE` | slice (a `Z_KIND_STRUCT` with members `ptr` and `len`) |

### Building a pack

For a call `f(fixed..., a, b, c)` the caller:

1. Copies each trailing argument into a fresh temporary of its own type. Normal
   promotions are undone: a `char` argument stays a 1-byte `char`, and a `float` stays a
   `float`. Arrays and functions decay to pointers, as in any C call.
2. Fills a caller-owned `Any[n]` array with `{&TypeInfo_of(T), &temporary}`.
3. Passes `Args{items, n}`. A call with no trailing arguments passes `{null, 0}`.

Two forwarding rules apply:
- If the only trailing argument is already an `Args`, it is forwarded unchanged. This is how
  `log` passes its `args` straight to `io::println`.
- An argument of type `z::reflect::Any` is forwarded as the value it describes, so it is not
  wrapped a second time.

All of this storage lives in the caller's frame. It is valid only for the duration of the
call; copy anything the callee needs to keep.

### TypeInfo emission

Each object emits the `TypeInfo` records it needs, with internal linkage:
- `__zti_<code>` is the record;
- `__ztf_<code>` is the field table.

The same type can therefore have several `TypeInfo` addresses across a program. Compare
types with `z::reflect::same` (which compares `name` codes) or `z::reflect::is`, never by
pointer.

Every record gets its full field table, including records reached through a pointer, so a
serializer can follow `Node *next` and still see `Node`'s members. Self-referential types such
as linked lists stay finite because each object emits one `__zti_` symbol per type code, and a
pointer back to a type that is already being described refers to that symbol.

`Field.tag` holds the member's [field tag](./serialization.md#field-tags) exactly as written
between the backticks, or null when it has none. Tags are part of a struct's exported metadata
(`@ztags` lines in `.sym` files), so types imported from other modules and libraries keep them.

### Backend support

Packs are built by the ZIR lowering, which every backend shares, so `native` (the default),
`llvm` and `c` lay them out identically and can call each other's pack-taking functions.

## Interaction with C

- `c::` functions use the C convention and plain names, so C code can call them directly.
  An executable's entry point must be `int c::main()`.
- C's own `...` keeps the C variadic convention and C's promotions. Use it for `printf`-style
  interop, and use `...args` between Z functions.
- C code can call a pack-taking Z function. It passes a `struct { const Any *items; size_t count; }`
  built by hand, with `TypeInfo` records that follow the layout above.
