# Rustls from crates.io

This example uses `rustls = cargo:rustls-ffi` to fetch the official C API for
[Rustls](https://crates.io/crates/rustls-ffi), a TLS library implemented in Rust.
There is no local Rust wrapper or checked-in C header: `zc` builds the upstream
crate, binds the `rustls.h` header the crate ships, generates the `rust::rustls` Z module, and links it.

On a Linux GNU host, install Cargo, Rust, CMake, and a C toolchain
(the default Rustls crypto provider builds native code). After building `zc`
and the Z standard library, run this from the repository root:

```sh
build/zc run examples/rustls
```

The program prints the linked Rustls version and lists the default provider's
cipher suites. It calls Rustls to look up each suite's numeric ID and name,
exercising both opaque pointers and a struct returned by value through the
generated bindings. The initial fetch requires network access, but the
executable itself does not connect to a server.
