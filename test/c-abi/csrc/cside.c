#include <stdarg.h>
#include "abi.h"
extern void z_report(const char *what, int line);
#define REPORT(what, line) z_report(what, line)
#define IMPL(n) c_##n
#include "impl.h"
#undef IMPL
#define CALL(n) z_##n
#include "checks.h"
int c_call_z(void) { return run_checks(); }
