#ifndef GSEL_H
#define GSEL_H
#define GS_KIND(x) _Generic((x), int: 1, double: 2, default: 0)
static inline int gs_unused(double d) { return _Generic(d, double: 2, default: 0); }
static inline int gs_kind(int v) { return _Generic(v, int: 1, default: 0); }
#endif
