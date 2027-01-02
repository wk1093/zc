#!/bin/bash
# API docs (`zc doc`, `zc build --emit-docs`): every exported declaration with
# its comment, inside the generic blocks it belongs to; private declarations,
# bodies, tests and `#define`s left out.
# usage: run.sh <zc>
ZC=$(realpath "$1"); BACKEND=${BACKEND:-native}
cd "$(dirname "$0")"
ZSTD=$(realpath ../../zstd/build)
rm -rf work && mkdir -p work/shapes/src && cd work
printf '[project]\nname = shapes\ntarget = stlib\noutput = shapes\n\n[build]\nsrc = src\nout = build\nlib_dirs = %s\noperators = true\n' \
    "$ZSTD" > shapes/project.zproj
cat > shapes/src/util.z <<'Z'
/// Twice the value.
int twice(int x) { return x * 2; }
Z
cat > shapes/src/geo.z <<'Z'
ns shapes::geo;

import z;
export import shapes::util;

#define PRIVATE_LIMIT 3
/// Flags for `Point` printing,
/// split over two lines.
#Xdefine POINT_FLAGS (1 | \
                     2)

/// The unit length.
const double UNIT = 1.0;
const char *NAMES[] = {
    "a",
    "b",
};
/// How many points were made.
int created = 0;
static int hidden_counter = 0;

typedef int (*Visit)(int);

// ---- Points ----

/// A point in the plane.
struct Point {
    double x;   /// horizontal
    double y;
};

enum class Side : int { LEFT, RIGHT };

interface Measured {
    double size();
}

Point make(double x, double y);

/// Makes a point.
Point make(double x, double y) {
    created++;
    return {x, y};
}

static Point Point::origin() { return {0, 0}; }

double Point::size() { return self->x + self->y; }

prop double Point::sum { return self->x + self->y; }

Point operator+(Point a, Point b) { return {a.x + b.x, a.y + b.y}; }

static int helper() { return 1; }

int c::shapes_version() { return 1; }

// ---- Containers ----

generic<T> {
    /// A pair of values.
    struct Pair {
        T first;
        T second;
    };

    /// Swaps the values.
    void Pair::swap() {
        T t = self->first;
        self->first = self->second;
        self->second = t;
    }

    generic<U> {
        U Pair::map(U (*f)(T)) { return f(self->first); }
    }
}

generic<T: Measured> {
    double measure(T value) { return value.size(); }
}

cextern {
    int abs(int);
}

test "twice" {
    expect(shapes::util::twice(2) == 4);
}
Z
"$ZC" doc shapes --dir=api | sed "s|$PWD/||"
ls api
cat api/shapes.geo.z
echo "== build --emit-docs"
"$ZC" build shapes --backend="$BACKEND" --emit-docs 2>&1 | grep -E '^(error|Build complete)'
diff -r api shapes/build/doc/shapes && echo "same as zc doc"
echo "== installed docs (documented only)"
"$ZC" install shapes --backend="$BACKEND" --prefix="$PWD/prefix" 2>&1 | grep -F 'doc/' | sed "s|$PWD/||"
cat prefix/lib/z/doc/shapes/shapes.geo.z
cd .. && rm -rf work
