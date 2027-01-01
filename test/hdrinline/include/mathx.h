#ifndef MATHX_H
#define MATHX_H
#include <stdbool.h>
#define MX_SCALE 3
typedef struct { int x, y; } mx_vec;
static const int mx_table[4] = {10, 20, 30, 40};
static inline int mx_helper(int v) { return v * MX_SCALE; }
static inline int mx_lookup(unsigned i) { return mx_table[i & 3] + mx_helper((int)i); }
static inline mx_vec mx_add(mx_vec a, mx_vec b) { mx_vec r = { a.x + b.x, a.y + b.y }; return r; }
static inline int mx_sum(int n, ...) {
    __builtin_va_list ap; __builtin_va_start(ap, n);
    int s = 0; for (int i = 0; i < n; i++) s += __builtin_va_arg(ap, int);
    __builtin_va_end(ap); return s;
}
static inline bool mx_bool(bool enabled, const bool *);
static inline bool mx_bool(bool enabled, const bool *invert) { return enabled != *invert; }
#endif
