#ifndef ABI_H
#define ABI_H
typedef struct { signed char a; } S1;
typedef struct { short a; char b; } S3;
typedef struct { int a, b; } S8;
typedef struct { int a, b, c; } S12;
typedef struct { long long a, b; } S16;
typedef struct { long long a, b, c; } S24;
typedef struct { float x, y; } F2;
typedef struct { float x, y, z; } F3;
typedef struct { double a, b, c, d; } D4;
typedef struct { double a, b, c, d, e; } D5;
typedef struct { float f; int i; } FI;
typedef struct { double d; int i; } DI;
typedef struct { int i; double d; } ID;
typedef struct { char c[3]; } C3;
typedef struct { float f[2]; float g; } FA3;
typedef struct { long double v; } LD1;
typedef struct { unsigned a : 3; int b : 9; unsigned c : 20; } BF;

/* C side, called by Z */
signed char c_sc(signed char a, signed char b);
unsigned short c_us(unsigned short a, unsigned short b);
long long c_ll(int a, long long b, unsigned c);
float c_f(float a, double b, float c);
double c_mix(int a, double b, int c, float d, long long e, double f);
long double c_ld(long double a, double b);
S1 c_s1(S1 a, S1 b);
S3 c_s3(S3 a);
S8 c_s8(S8 a, int k);
S12 c_s12(S12 a, S12 b);
S16 c_s16(S16 a, S16 b);
S24 c_s24(S24 a, S24 b);
F2 c_f2(F2 a, F2 b);
F3 c_f3(F3 a, float k);
D4 c_d4(D4 a, D4 b);
D5 c_d5(D5 a);
FI c_fi(FI a);
DI c_di(DI a);
ID c_id(ID a);
C3 c_c3(C3 a);
FA3 c_fa3(FA3 a);
LD1 c_ld1(LD1 a);
BF c_bf(BF a);
long long c_many(int a, int b, int c, int d, int e, int f, int g, int h, int i, int j, S16 s, int k);
double c_manyf(double a, double b, double c, double d, double e, double f, double g, double h,
               double i, double j, F3 s, float k);
long long c_vsum(int n, ...);
double c_vsumd(int n, ...);

/* Z side, called by C */
signed char z_sc(signed char a, signed char b);
unsigned short z_us(unsigned short a, unsigned short b);
long long z_ll(int a, long long b, unsigned c);
float z_f(float a, double b, float c);
double z_mix(int a, double b, int c, float d, long long e, double f);
long double z_ld(long double a, double b);
S1 z_s1(S1 a, S1 b);
S3 z_s3(S3 a);
S8 z_s8(S8 a, int k);
S12 z_s12(S12 a, S12 b);
S16 z_s16(S16 a, S16 b);
S24 z_s24(S24 a, S24 b);
F2 z_f2(F2 a, F2 b);
F3 z_f3(F3 a, float k);
D4 z_d4(D4 a, D4 b);
D5 z_d5(D5 a);
FI z_fi(FI a);
DI z_di(DI a);
ID z_id(ID a);
C3 z_c3(C3 a);
FA3 z_fa3(FA3 a);
LD1 z_ld1(LD1 a);
BF z_bf(BF a);
long long z_many(int a, int b, int c, int d, int e, int f, int g, int h, int i, int j, S16 s, int k);
double z_manyf(double a, double b, double c, double d, double e, double f, double g, double h,
               double i, double j, F3 s, float k);
long long z_vsum(int n, ...);
double z_vsumd(int n, ...);

int c_call_z(void);
#endif
