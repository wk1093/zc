#!/bin/bash
# Packages: zc publish into a local registry, [deps] resolution (registry,
# path and git sources), zc.lock stickiness, zc update / add / fetch, and
# conflict and checksum errors.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-llvm}
cd "$(dirname "$0")"
ZSTD=$(realpath ../../zstd/build)
rm -rf work && mkdir work && cd work
W=$PWD
export ZC_REGISTRY=$W/reg ZC_CACHE=$W/cache ZC_CONFIG=$W/cfg
unset ZC_DYLIB_DIR ZC_PREFIX
mkdir -p cfg && printf '[registries]\ncompany = %s/company\n' "$W" > cfg/registries

project() { # name target version [deps...]
    local name=$1 target=$2 version=$3; shift 3
    mkdir -p "$name/src"
    printf '[project]\nname = %s\ntarget = %s\nversion = %s\n\n[build]\nsrc = src\nout = build\nlib_dirs = %s\ndylib_dirs = %s/none\n' \
        "$name" "$target" "$version" "$ZSTD" "$W" > "$name/project.zproj"
    if [ $# -gt 0 ]; then
        printf '\n[deps]\n' >> "$name/project.zproj"
        for d in "$@"; do printf '%s\n' "$d" >> "$name/project.zproj"; done
    fi
}
show() { sed -E -e "s|$W/||g" -e 's/[0-9a-f]{12,}/HASH/g' -e 's|cache/build/[^/]*/|cache/build/TRIPLE/|' | grep -vE '^(Building project|  [a-z-]+ +.*-> |  \[ *[0-9]+/[0-9]+\] )'; }
zc() { "$ZC" "$@" --backend=$BACKEND 2>&1 | show; }
zcq() { "$ZC" "$@" 2>&1 | show; }
lock() { grep -E '^(name|version|source|deps)' "$1/zc.lock" | sed -E -e "s|$W/||g" -e 's/[0-9a-f]{40}/HASH/' | paste -sd' ' | sed 's/ name/\nname/g'; }

echo "== publish"
project shapes lib 1.0.0
printf 'int area(int w, int h) { return w * h; }\n' > shapes/src/geo.z
zc publish shapes
sed -i 's/^version = 1.0.0/version = 1.1.0/' shapes/project.zproj
printf 'int area(int w, int h) { return w * h; }\nint perimeter(int w, int h) { return 2 * (w + h); }\n' > shapes/src/geo.z
zc publish shapes
zc publish shapes
sed -i 's/^version = 1.1.0/version = 2.0.0/' shapes/project.zproj
printf 'long area(long w, long h) { return w * h; }\n' > shapes/src/geo.z
zc publish shapes
project extra lib 1.0.0 'shapes = ^1.0'
printf 'import shapes::geo;\nint double_area(int w, int h) { return geo::area(w, h) * 2; }\n' > extra/src/util.z
zc publish extra
(cd reg && find . -type f | sort)
grep -c '"version"' reg/index/shapes.json

echo "== resolve (registry, path, git)"
project local lib 0.3.0
printf 'int triple(int x) { return x * 3; }\n' > local/src/num.z
project gitlib lib 0.1.0
printf 'int seven() { return 7; }\n' > gitlib/src/g.z
(cd gitlib && git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -qm v1 && git tag v1)
printf 'int seven() { return 8; }\n' > gitlib/src/g.z
(cd gitlib && git -c user.name=t -c user.email=t@t commit -qam v2)
project app exe 0.1.0 'extra = 1' 'shapes = ~1.0' 'local = path:../local' "gitlib = git:file://$W/gitlib#v1"
printf 'import z::io;\nimport extra::util;\nimport shapes::geo;\nimport local::num;\nimport gitlib::g;\nint c::main() {\n    io::printf("%%d %%d %%d %%d\\n", util::double_area(3, 4), geo::area(2, 5), num::triple(5), g::seven());\n    return 0;\n}\n' > app/src/main.z
zc run app
lock app

echo "== the lock wins over newer versions"
sed -i 's/^shapes = ~1.0/shapes = ^1.0/' app/project.zproj
zc build app | grep -E 'Adding|Updating|error'
lock app | grep '^name = "shapes"'
zcq update shapes --project=app
lock app | grep '^name = "shapes"'
printf 'import z::io;\nimport shapes::geo;\nint c::main() { io::printf("%%d\\n", geo::perimeter(2, 3)); return 0; }\n' > app/src/main.z
zc run app | tail -1

echo "== fetch from a clean cache"
rm -rf cache
zc fetch app

echo "== registry packages built from source"
rm -rf cache
ZC_BUILD_FROM_SOURCE=1 zc run app | grep -vE '^ *(Cloning|Downloading)'
ls cache/build/*/ | sort

echo "== add"
project tool exe 0.1.0
printf 'import z::io;\nimport shapes::geo;\nint c::main() { io::printf("%%ld\\n", geo::area(6, 7)); return 0; }\n' > tool/src/main.z
zcq add shapes --project=tool
zcq add local --path=../local --project=tool
sed -n '/\[deps\]/,$p' tool/project.zproj
zc run tool | tail -1
zcq add nope --project=tool
zcq add shapes@^9 --project=tool

echo "== named registry"
mkdir -p company
sed -i 's/^\[build\]/[build]\nlibs = -lm/' local/project.zproj
zc publish local --registry=company
tar -xzOf company/pkg/local/local-0.3.0.zpkg ./zpkg.toml | grep -E '^(name|z_abi|deps|cdeps)'

project corp exe 0.1.0 'local = { version = "0.3", registry = "company" }'
printf 'import z::io;\nimport local::num;\nint c::main() { io::printf("%%d\\n", num::triple(14)); return 0; }\n' > corp/src/main.z
zc run corp | tail -1
lock corp

echo "== conflicts"
project bad exe 0.1.0 'extra = 1' 'shapes = 2'
printf 'int c::main() { return 0; }\n' > bad/src/main.z
zc build bad
project bad2 exe 0.1.0 'shapes = >=3'
printf 'int c::main() { return 0; }\n' > bad2/src/main.z
zc build bad2
project bad3 exe 0.1.0 'shapes = banana'
printf 'int c::main() { return 0; }\n' > bad3/src/main.z
zc build bad3

echo "== checksum"
rm -rf cache
printf 'garbage' > reg/pkg/extra/extra-1.0.0.zpkg
zc build app

echo "== git registry (in-tree and external git with subdir)"
mkdir -p extrepo/pkg/src
printf '[project]\nname = extpkg\ntarget = lib\nversion = 1.0.0\n\n[build]\nsrc = src\nout = build\n' > extrepo/pkg/project.zproj
printf 'int answer() { return 42; }\n' > extrepo/pkg/src/ans.z
(cd extrepo && git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -qm v1 && git tag v1.0.0)

mkdir -p gitreg/index gitreg/packages/inpkg/src
printf '[project]\nname = inpkg\ntarget = lib\nversion = 1.0.0\n\n[build]\nsrc = src\nout = build\n' > gitreg/packages/inpkg/project.zproj
printf 'int val() { return 10; }\n' > gitreg/packages/inpkg/src/v.z
printf '{\n  "name": "inpkg",\n  "versions": [\n    { "version": "1.0.0", "source": "in-tree", "path": "packages/inpkg", "deps": {} }\n  ]\n}\n' > gitreg/index/inpkg.json
printf '{\n  "name": "extpkg",\n  "versions": [\n    { "version": "1.0.0", "source": "git", "git": "file://%s/extrepo", "rev": "v1.0.0", "subdir": "pkg", "deps": {} }\n  ]\n}\n' "$W" > gitreg/index/extpkg.json
(cd gitreg && git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -qm init && git tag inpkg-1.0.0)
printf '[registries]\ncompany = %s/company\ngitreg = git+file://%s/gitreg\n' "$W" "$W" > cfg/registries

project gapp exe 0.1.0
printf 'import z::io;\nimport inpkg::v;\nimport extpkg::ans;\nint c::main() { io::printf("%%d %%d\\n", v::val(), ans::answer()); return 0; }\n' > gapp/src/main.z
zcq add inpkg --registry=gitreg --project=gapp
zcq add extpkg --registry=gitreg --project=gapp
zc run gapp | tail -1
lock gapp

# Bump in-tree package to 1.1.0 while keeping 1.0.0 pinned to tag inpkg-1.0.0.
sed -i 's/^version = 1.0.0/version = 1.1.0/' gitreg/packages/inpkg/project.zproj
printf 'int val() { return 20; }\n' > gitreg/packages/inpkg/src/v.z
printf '{\n  "name": "inpkg",\n  "versions": [\n    { "version": "1.0.0", "source": "in-tree", "path": "packages/inpkg", "rev": "inpkg-1.0.0", "deps": {} },\n    { "version": "1.1.0", "source": "in-tree", "path": "packages/inpkg", "deps": {} }\n  ]\n}\n' > gitreg/index/inpkg.json
(cd gitreg && git add -A && git -c user.name=t -c user.email=t@t commit -qm bump)

# Lock keeps 1.0.0 until `zc update inpkg`.
zc run gapp | tail -1
zcq update inpkg --project=gapp
zc run gapp | tail -1
lock gapp | grep '^name = "inpkg"'

# Clean cache fetch from git registry.
rm -rf cache
zc fetch gapp
cd .. && rm -rf work
