#!/usr/bin/env bash
set -eu
ZC=$1
case "$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')" in
    *-unknown-linux-gnu) ;;
    *) exit 0 ;;
esac
command -v cargo >/dev/null && command -v cbindgen >/dev/null || exit 0
export ZC_CACHE=$PWD/cache
export CARGO_NET_OFFLINE=true
BACKEND=${BACKEND:-native}
fail() { echo "$1"; cat build.log; exit 1; }

build() { "$ZC" build . --backend="$BACKEND" > build.log 2>&1 || fail "build failed"; }
expected() { printf '%s\n24 4 1\nhello, z\n12 invalid digit found in string\n42\n2 bc\n3 1 6 1 2\n' "$1"; }
build
[ "$(./build/rust_app)" = "$(expected 42)" ] || fail "Rust calls returned the wrong values"
grep -q '^name = "mathffi"$' zc.lock && grep -q '^version = "0.1.0"$' zc.lock &&
    grep -q '^source = "rust+' zc.lock || fail "Rust package not recorded in zc.lock"
grep -q '/build/deps/mathffi' build/.deps && [ -f build/deps/mathffi/include/zc_rust_mathffi.h ] &&
    [ -f build/deps/mathffi/src/rust.zgen ] || fail "generated Z package not in the project build directory"
# A plain Rust crate gets a generated bridge crate plus a Z module per Rust module.
[ -f build/deps/geo/bridge/lib.rs ] && [ -f build/deps/geo/src/shapes.z ] &&
    grep -q '^ns rust::geo::shapes;' build/deps/geo/src/shapes.z || fail "native Rust bridge not generated"
# Generic items are bridged only for the instantiations listed under [rust.geo].
grep -q 'size: generic over <S: AsRef>; list concrete types as `size = ...` under \[rust.geo\]' build/deps/geo/src/lib.z ||
    fail "unconfigured generic function not reported as skipped"
grep -q 'warning: \[rust.geo\] `nope` is not a generic function' build.log || fail "unknown [rust.geo] item not reported"

build
if grep -qE '^  (bindgen|front|link) ' build.log; then fail "unchanged Rust dependency rebuilt"; fi

sed -i 's/point.x + point.y/point.x + point.y + 1/' crate/src/lib.rs
build
[ "$(./build/rust_app)" = "$(expected 43)" ] || fail "changed Rust code did not relink"

sed -i 's/rust_sum/rust_sum_new/' crate/src/lib.rs src/main.z
build
[ "$(./build/rust_app)" = "$(expected 43)" ] || fail "changed Rust API did not regenerate bindings"

sed -i 's/greet(name: &str) -> String {/greet(name: \&str) -> String {\n    let name = name.to_uppercase();/' native/src/lib.rs
build
[ "$(./build/rust_app | sed -n 3p)" = "hello, Z" ] || fail "changed native Rust code did not relink"
sed -i '/to_uppercase/d' native/src/lib.rs

# A crate that ships its own C header is bound with it instead of cbindgen.
mkdir -p crate/include
printf '#include <stdint.h>\ntypedef struct Point { int32_t x; int32_t y; } Point;\nint32_t rust_sum_new(Point point);\n' \
    > crate/include/mathffi.h
cp crate/Cargo.toml Cargo.toml.orig
printf '\n[package.metadata.capi.install.include]\nasset = [{ from = "include/mathffi.h" }]\n' >> crate/Cargo.toml
build
[ "$(./build/rust_app)" = "$(expected 43)" ] || fail "shipped-header Rust call returned the wrong value"
[ -f build/deps/mathffi/include/mathffi.h ] && [ ! -e build/deps/mathffi/include/zc_rust_mathffi.h ] &&
    grep -q '^headers = mathffi.h$' build/deps/mathffi/src/rust.zgen || fail "shipped header not used"
mv Cargo.toml.orig crate/Cargo.toml

# Publish fixture versions to a local registry so Cargo resolves, downloads and
# unpacks a real registry package without network access.
export CARGO_HOME=$PWD/cargo-home
mkdir -p "$CARGO_HOME" registry/index/ru/st .cargo
cat > .cargo/config.toml <<EOF
[source.crates-io]
replace-with = "fixture"
[source.fixture]
local-registry = "$PWD/registry"
EOF
publish_fixture() {
    local name=$1 version=$2 source=$3 deps=$4 release=$1-$2 archive
    archive=registry/$release.crate
    mkdir -p "packages/$release"
    cp -R "$source/src" "$source/Cargo.toml" "packages/$release/"
    sed -i "s/0.1.0/$version/" "packages/$release/Cargo.toml"
    tar -czf "$archive" -C packages "$release"
    local checksum
    checksum=$(sha256sum "$archive" | cut -d ' ' -f1)
    printf '{"name":"%s","vers":"%s","deps":%s,"cksum":"%s","features":{},"yanked":false}\n' \
        "$name" "$version" "$deps" "$checksum" >> "registry/index/ru/st/$name"
}
mkdir -p helper/src
printf '[package]\nname = "rust-helper"\nversion = "0.1.0"\nedition = "2021"\n' > helper/Cargo.toml
printf 'pub fn offset() -> i32 { 1 }\n' > helper/src/lib.rs
publish_fixture rust-helper 0.1.0 helper '[]'
printf '\n[dependencies]\nrust-helper = "0.1"\n' >> crate/Cargo.toml
sed -i 's/point.y + 1/point.y + rust_helper::offset()/' crate/src/lib.rs
deps='[{"name":"rust-helper","req":"^0.1","features":[],"optional":false,"default_features":true,"target":null,"kind":"normal"}]'
publish_fixture rust-ffi-example 0.1.0 crate "$deps"
sed -i 's/rust:crate/cargo:rust-ffi-example/' project.zproj
build
[ "$(./build/rust_app)" = "$(expected 43)" ] || fail "registry Rust call returned the wrong value"
grep -q '^source = "cargo+rust-ffi-example"$' zc.lock || fail "Cargo source not recorded in zc.lock"
if find "$CARGO_HOME/registry/src" -name Cargo.lock | grep -q .; then fail "build modified Cargo's registry source"; fi

sed -i 's/rust_helper::offset()/rust_helper::offset() + 1/' crate/src/lib.rs
publish_fixture rust-ffi-example 0.1.1 crate "$deps"
build
[ "$(./build/rust_app)" = "$(expected 43)" ] || fail "Cargo package did not stay pinned"
grep -q '^version = "0.1.0"$' zc.lock || fail "Cargo version did not stay pinned"
"$ZC" update mathffi > build.log 2>&1 || fail "Cargo update failed"
build
[ "$(./build/rust_app)" = "$(expected 44)" ] || fail "updated Cargo package did not link"
grep -q '^version = "0.1.1"$' zc.lock || fail "updated Cargo version not recorded"
