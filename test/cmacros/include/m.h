#include <stdio.h>
#include <assert.h>
#include <errno.h>
#include <limits.h>
#include <stdint.h>
#include <string.h>
#include <ctype.h>
#include <signal.h>
#include <sys/stat.h>
#define ARRAY_SIZE(a) (sizeof(a) / sizeof((a)[0]))
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#define STR(x) #x
#define XSTR(x) STR(x)
#define CAT(a, b) a##b
#define SWAP(a, b) do { int t_ = (a); (a) = (b); (b) = t_; } while (0)
#define LOG(fmt, ...) printf("[log] " fmt "\n", ##__VA_ARGS__)
#define LOG2(...) printf(__VA_ARGS__)
#define SQ(x) ({ int y_ = (x); y_ * y_; })
#define VERSION "1.2"
#define FLAGS (1u << 3 | 1u << 1)
#define PI 3.14159
#define NEG (-1)
#define CASTED ((uint16_t)0xffff)
#define ZERO_INIT {0}
#define unused_attr __attribute__((unused))
enum CMode { C_ACTIVE = 3 };
#define C_LOCAL_ENUM() ({ enum { Local = 8 }; Local; })
struct CPair { int a; int b; };
#define IOR(n, t) ((n) | (sizeof(t) << 16))
#define GETPAIR IOR(7, struct CPair)
#define MODE_SIZE sizeof(enum CMode)
