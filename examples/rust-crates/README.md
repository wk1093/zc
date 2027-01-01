# Rust crates from crates.io

This example uses three popular pure-Rust crates straight from crates.io:

```toml
[deps]
md = cargo:pulldown-cmark
regex = cargo:regex
b64 = cargo:base64
```

Generic Rust functions need concrete types, so the project lists the instantiations it uses:

```ini
[rust.md]
html::push_html = Parser

[rust.regex]
Regex::replace_all = fn(&Captures) -> String

[rust.b64]
engine::GeneralPurpose::encode = &str
```

None of the crates has a C API. `zc` reads each crate's public API from rustdoc, generates a small
Rust bridge crate plus one Z module per Rust module (`rust::md`, `rust::md::html`,
`rust::b64::engine::general_purpose`, ...), and links everything. The program:

- rewrites issue references such as `#12` into Markdown links with `Regex::replace_all`, passing a
  Z function as the replacement callback,
- walks pulldown-cmark's event iterator to print an outline, matching on `Event` and `Tag` variants,
- renders the document with `html::push_html` into a Z `string::String`, and
- encodes the page as a `data:` URL with base64's `STANDARD` engine.

On a Linux GNU host with Cargo and Rust installed, build `zc` and the Z standard library, then run
this from the repository root:

```sh
build/zc run examples/rust-crates
```

The first build needs network access to download the crates. The generated bridge and Z modules
are in `examples/rust-crates/build/deps/<name>/`; see [Rust crates](../../docs/registry.md#rust-crates)
for how Rust types map to Z.
