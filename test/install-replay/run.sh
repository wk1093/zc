#!/bin/bash
# `zc install` reuses the dependencies the last `zc build` prepared
# (<out>/.zc-deps-state) while the project, zc.lock and the dependency configs
# are unchanged, so it works with a different cache root (as with sudo) and
# without git; a changed project file resolves the dependencies again.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-native}
cd "$(dirname "$0")"
ZSTD=$(realpath ../../zstd/build)
rm -rf work && mkdir work && cd work
W=$PWD
export ZC_CACHE=$W/cache ZC_CONFIG=$W/cfg
unset ZC_DYLIB_DIR ZC_PREFIX ZC_REGISTRY

project() { # name target [deps...]
    local name=$1 target=$2; shift 2
    mkdir -p "$name/src"
    printf '[project]\nname = %s\ntarget = %s\nversion = 1.0.0\n\n[build]\nsrc = src\nout = build\nlib_dirs = %s\ndylib_dirs = %s/none\n' \
        "$name" "$target" "$ZSTD" "$W" > "$name/project.zproj"
    if [ $# -gt 0 ]; then
        printf '\n[deps]\n' >> "$name/project.zproj"
        for d in "$@"; do printf '%s\n' "$d" >> "$name/project.zproj"; done
    fi
}
run() { "$ZC" "$@" --backend="$BACKEND" > log.txt 2>&1 || { echo "zc $*: failed"; cat log.txt; exit 1; }; }

project gitlib lib
printf 'int seven() { return 7; }\n' > gitlib/src/g.z
(cd gitlib && git init -q && git add -A && git -c user.name=t -c user.email=t@t commit -qm v1 && git tag v1)
project local lib
printf 'int three() { return 3; }\n' > local/src/num.z
project app exe "gitlib = git:file://$W/gitlib#v1" 'local = path:../local'
printf '\n[install]\ndeps = true\n' >> app/project.zproj
printf 'import z::io;\nimport gitlib::g;\nimport local::num;\nint c::main() { io::printf("%%d %%d\\n", g::seven(), num::three()); return 0; }\n' > app/src/main.z

run build app
# As `sudo zc install`: another cache root, and no git to fetch with.
mkdir bin && printf '#!/bin/sh\necho "git: not available" >&2\nexit 1\n' > bin/git && chmod +x bin/git
nogit() { ZC_CACHE=$W/rootcache PATH=$W/bin:$PATH "$@"; }
nogit "$ZC" install app --prefix="$W/prefix" --backend="$BACKEND" > log.txt 2>&1 || { echo "replayed install failed"; cat log.txt; exit 1; }
"$W/prefix/bin/app"
ls prefix/lib/z/.installed | sort | paste -sd' '
test -e rootcache && echo "rootcache used" || echo "cache untouched"

# A path dependency edited after the build is rebuilt from the recorded state.
printf 'int three() { return 33; }\n' > local/src/num.z
nogit "$ZC" install app --prefix="$W/prefix" --backend="$BACKEND" > log.txt 2>&1 || { echo "install after edit failed"; cat log.txt; exit 1; }
"$W/prefix/bin/app"

# A recorded include directory that no longer exists makes the state stale too.
cp app/build/.zc-deps-state state.bak
printf 'I %s/gone/include\n' "$W" >> app/build/.zc-deps-state
ZC_CACHE=$W/rootcache "$ZC" install app --prefix="$W/prefix" --backend="$BACKEND" > log.txt 2>&1 || { echo "install with missing include dir failed"; cat log.txt; exit 1; }
test -e rootcache && echo "rootcache used" || echo "cache untouched"
rm -rf rootcache && cp state.bak app/build/.zc-deps-state

# A changed project file makes the state stale: the dependencies resolve again.
printf '; edited\n' >> app/project.zproj
ZC_CACHE=$W/rootcache "$ZC" install app --prefix="$W/prefix" --backend="$BACKEND" > log.txt 2>&1 || { echo "resolving install failed"; cat log.txt; exit 1; }
test -e rootcache && echo "rootcache used" || echo "cache untouched"

# Under sudo, install first runs `zc build` as $SUDO_USER (a fake sudo here
# that restores the user's cache and git), so a stale state needs no root
# cache: the project file is edited again and root still resolves nothing.
rm -rf rootcache
printf '; edited again\n' >> app/project.zproj
printf '#!/bin/sh\necho "sudo $*" | sed "s|%s|W|g" >> %s/sudo.log\nshift 4\nexec env ZC_CACHE=%s/cache PATH=%s "$@"\n' \
    "$W" "$W" "$W" "$PATH" > bin/sudo && chmod +x bin/sudo
SUDO_USER=alice SUDO_UID=$(( $(id -u) + 1 )) nogit "$ZC" install app --prefix="$W/prefix" --backend="$BACKEND" > log.txt 2>&1 ||
    { echo "sudo install failed"; cat log.txt; exit 1; }
sed -e "s|$ZC|ZC|" -e "s|=$BACKEND\$|=BACKEND|" sudo.log
grep -c "^Building as alice" log.txt
test -e rootcache && echo "rootcache used" || echo "cache untouched"
"$W/prefix/bin/app"
cd .. && rm -rf work
