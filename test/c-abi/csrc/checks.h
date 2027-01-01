/* CHECKS: returns the number of failures; CALL(x) names the callee. */
static int run_checks(void) {
    int bad = 0;
#define EXPECT(cond) do { if (!(cond)) { bad++; REPORT(#cond, __LINE__); } } while (0)
    EXPECT(CALL(sc)(-3, 7) == -21);
    EXPECT(CALL(us)(65000, 500) == (unsigned short)65500);
    EXPECT(CALL(ll)(-7, 1000000000000LL, 4000000000u) == -7000000000000LL + 4000000000LL);
    EXPECT(CALL(f)(1.5f, 2.0, 0.25f) == 3.25f);
    EXPECT(CALL(mix)(1, 2.5, 3, 0.5f, 4, 0.25) == 1 + 7.5 + 0.5 + 1.0);
    EXPECT(CALL(ld)(1.25L, 0.5) == 3.0L);
    { S1 a = {5}, b = {-9}; EXPECT(CALL(s1)(a, b).a == -4); }
    { S3 a = {-300, 'x'}; S3 r = CALL(s3)(a); EXPECT(r.a == -900 && r.b == 'y'); }
    { S8 a = {6, 9}; S8 r = CALL(s8)(a, 3); EXPECT(r.a == 18 && r.b == 6); }
    { S12 a = {1, 2, 3}, b = {10, 20, 30}; S12 r = CALL(s12)(a, b); EXPECT(r.a == 11 && r.b == 22 && r.c == 90); }
    { S16 a = {100, 7}, b = {1, -3}; S16 r = CALL(s16)(a, b); EXPECT(r.a == 99 && r.b == -21); }
    { S24 a = {1, 2, 3}, b = {10, 20, 30}; S24 r = CALL(s24)(a, b); EXPECT(r.a == 31 && r.b == 22 && r.c == 13); }
    { F2 a = {1, 2}, b = {3, 4}; F2 r = CALL(f2)(a, b); EXPECT(r.x == 5 && r.y == 6); }
    { F3 a = {1, 2, 3}; F3 r = CALL(f3)(a, 2); EXPECT(r.x == 2 && r.y == 4 && r.z == 1); }
    { D4 a = {1, 2, 3, 4}, b = {2, 3, 4, 5}; D4 r = CALL(d4)(a, b);
      EXPECT(r.a == 6 && r.b == 8 && r.c == 0 && r.d == 2); }
    { D5 a = {1, 2, 3, 4, 5}; D5 r = CALL(d5)(a); EXPECT(r.a == 5 && r.b == 4 && r.c == 3 && r.d == 2 && r.e == 1); }
    { FI a = {1.5f, 4}; FI r = CALL(fi)(a); EXPECT(r.f == 6 && r.i == 5); }
    { DI a = {0.5, 3}; DI r = CALL(di)(a); EXPECT(r.d == 3.5 && r.i == 6); }
    { ID a = {4, 0.5}; ID r = CALL(id)(a); EXPECT(r.i == 3 && r.d == 2); }
    { C3 a = {{'a', 'b', 'c'}}; C3 r = CALL(c3)(a); EXPECT(r.c[0] == 'c' && r.c[1] == 'b' && r.c[2] == 'a'); }
    { FA3 a = {{1, 2}, 3}; FA3 r = CALL(fa3)(a); EXPECT(r.f[0] == 3 && r.f[1] == 1 && r.g == 2); }
    { LD1 a = {10.0L}; EXPECT(CALL(ld1)(a).v == 2.5L); }
    { BF a = {5, -100, 1000}; BF r = CALL(bf)(a); EXPECT(r.a == 6 && r.b == -200 && r.c == 1007); }
    { S16 s = {100, 1000};
      EXPECT(CALL(many)(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, s, 2) == 385 + 1100 + 12000 + 26); }
    { F3 s = {1, 2, 3};
      EXPECT(CALL(manyf)(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, s, 0.5f) == 385 + 11 + 24 + 39 + 7); }
    EXPECT(CALL(vsum)(5, 1, 2LL, 3, 4LL, 5) == (((1 * 3 + 2) * 3 + 3) * 3 + 4) * 3 + 5);
    EXPECT(CALL(vsum)(12, 1, 2LL, 3, 4LL, 5, 6LL, 7, 8LL, 9, 10LL, 11, 12LL) > 0);
    EXPECT(CALL(vsumd)(4, 0.5, 1.5, 2, 3.0) == ((0.5 * 3 + 1.5) * 3 + 2) * 3 + 3.0);
    EXPECT(CALL(vsumd)(11, 1.0, 2.0, 3, 4.0, 5.0, 6, 7.0, 8.0, 9, 10.0, 11.0) > 0);
    return bad;
}
