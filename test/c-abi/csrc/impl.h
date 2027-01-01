/* IMPL(name) expands to the function name for the including side. */
signed char IMPL(sc)(signed char a, signed char b) { return (signed char)(a * b); }
unsigned short IMPL(us)(unsigned short a, unsigned short b) { return (unsigned short)(a + b); }
long long IMPL(ll)(int a, long long b, unsigned c) { return a * b + c; }
float IMPL(f)(float a, double b, float c) { return a * (float)b + c; }
double IMPL(mix)(int a, double b, int c, float d, long long e, double f) { return a + b * c + d + e * f; }
long double IMPL(ld)(long double a, double b) { return a * 2 + b; }
S1 IMPL(s1)(S1 a, S1 b) { S1 r; r.a = (char)(a.a + b.a); return r; }
S3 IMPL(s3)(S3 a) { S3 r; r.a = (short)(a.a * 3); r.b = (char)(a.b + 1); return r; }
S8 IMPL(s8)(S8 a, int k) { S8 r; r.a = a.a * k; r.b = a.b - k; return r; }
S12 IMPL(s12)(S12 a, S12 b) { S12 r; r.a = a.a + b.a; r.b = a.b + b.b; r.c = a.c * b.c; return r; }
S16 IMPL(s16)(S16 a, S16 b) { S16 r; r.a = a.a - b.a; r.b = a.b * b.b; return r; }
S24 IMPL(s24)(S24 a, S24 b) { S24 r; r.a = a.a + b.c; r.b = a.b + b.b; r.c = a.c + b.a; return r; }
F2 IMPL(f2)(F2 a, F2 b) { F2 r; r.x = a.x + b.y; r.y = a.y * b.x; return r; }
F3 IMPL(f3)(F3 a, float k) { F3 r; r.x = a.x * k; r.y = a.y + k; r.z = a.z - k; return r; }
D4 IMPL(d4)(D4 a, D4 b) { D4 r; r.a = a.a + b.d; r.b = a.b * b.c; r.c = a.c - b.b; r.d = a.d / b.a; return r; }
D5 IMPL(d5)(D5 a) { D5 r; r.a = a.e; r.b = a.d; r.c = a.c; r.d = a.b; r.e = a.a; return r; }
FI IMPL(fi)(FI a) { FI r; r.f = a.f * a.i; r.i = a.i + 1; return r; }
DI IMPL(di)(DI a) { DI r; r.d = a.d + a.i; r.i = a.i * 2; return r; }
ID IMPL(id)(ID a) { ID r; r.i = a.i - 1; r.d = a.d * a.i; return r; }
C3 IMPL(c3)(C3 a) { C3 r; r.c[0] = a.c[2]; r.c[1] = a.c[1]; r.c[2] = a.c[0]; return r; }
FA3 IMPL(fa3)(FA3 a) { FA3 r; r.f[0] = a.g; r.f[1] = a.f[0]; r.g = a.f[1]; return r; }
LD1 IMPL(ld1)(LD1 a) { LD1 r; r.v = a.v / 4; return r; }
BF IMPL(bf)(BF a) { BF r; r.a = a.a + 1; r.b = a.b * 2; r.c = a.c + 7; return r; }
long long IMPL(many)(int a, int b, int c, int d, int e, int f, int g, int h, int i, int j, S16 s, int k) {
    return a + 2*b + 3*c + 4*d + 5*e + 6*f + 7*g + 8*h + 9*i + 10*j + 11*s.a + 12*s.b + 13*k;
}
double IMPL(manyf)(double a, double b, double c, double d, double e, double f, double g, double h,
                   double i, double j, F3 s, float k) {
    return a + 2*b + 3*c + 4*d + 5*e + 6*f + 7*g + 8*h + 9*i + 10*j + 11*s.x + 12*s.y + 13*s.z + 14*k;
}
long long IMPL(vsum)(int n, ...) {
    va_list ap; va_start(ap, n);
    long long t = 0;
    for (int i = 0; i < n; i++) t = t * 3 + (i % 2 ? va_arg(ap, long long) : va_arg(ap, int));
    va_end(ap);
    return t;
}
double IMPL(vsumd)(int n, ...) {
    va_list ap; va_start(ap, n);
    double t = 0;
    for (int i = 0; i < n; i++) t = t * 3 + (i % 3 == 2 ? (double)va_arg(ap, int) : va_arg(ap, double));
    va_end(ap);
    return t;
}
