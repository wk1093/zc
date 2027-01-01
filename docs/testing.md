# Testing

Z has built-in unit tests: `test` blocks in any source file, run with `zc test`.

```c
// src/math.z
int add(int a, int b) { return a + b; }

test "add works" {
    expect(add(1, 2) == 3);
    expect(add(-1, 1) == 0, "negatives cancel");
}

test {                       // unnamed: reported as `math.z:9`
    expect(add(0, 0) == 0);
}
```

```sh
$ zc test
...
test add works ... ok
test math.z:9 ... ok

test result: ok. 2 passed; 0 failed; 0 filtered out
```

## `test` blocks

- `test "name" { ... }` or `test { ... }` declares a test. It is only recognised at file scope,
  where a declaration could start, so `test` is still an ordinary identifier everywhere else
  (`int test = 3;`).
- A test body is an ordinary function body with no parameters: it can use the file's imports,
  `static` functions and globals, and declare locals. Use `return;` to end a test early.
- `zc build` and `zc run` remove test blocks entirely, so test-only code costs nothing in normal
  builds. They are not type-checked there either; `zc test` and the language server check them.
- Each file can have any number of tests. They run in file order, in the order the build visits
  the files.

## `expect`

Inside a test block:

| Form | On failure prints |
|---|---|
| `expect(cond)` | `file:line: expectation failed: cond` (the condition's source text) |
| `expect(cond, message)` | `file:line: expectation failed: message` (`message` is a `const char *` expression) |

A failed expectation marks the test as failed but does not stop it, so every failed expectation
of a test is listed. Only a call written directly in the block is rewritten: `obj.expect(x)` and
`mod::expect(x)` are ordinary calls.

`r.unwrap()` directly in a test block gives the value of a `result`, or on an error prints
`file:line: unwrap failed: message`, fails the test and ends it (pending `defer`s run); the
remaining tests still run.

## `zc test`

```
zc test [project] [build options] [--no-run] [filter...]
```

- Builds the project in test mode into `build/test/` (separate from the normal build, so both
  stay incremental) as an executable `build/test/<output>-test`, then runs it. Library
  (`lib`/`dylib`) projects are tested the same way.
- The test build has its own generated `main`. The project's `c::main` is still compiled but
  renamed, so it never runs.
- Filters are substrings: only tests whose name contains one of them run, e.g. `zc test . add`.
  The first argument is taken as the project if it names one, otherwise as a filter.
- `--no-run` only builds the test executable; run it later with filters as arguments.
- The exit status is 0 if every selected test passed, otherwise 1.
- Build options are the same as for `zc build` (`--backend`, `--cc`, `--triple`, …).

## Testing the compiler

The compiler's own test suite is described in [Tooling](./tooling.md#testing-the-compiler).
