#include "side.h"
// WP-106 item 1: GNU noreturn changes FuncInfo.noreturn so types differ.
#ifdef B
void (*v)();
#else
void (*v)() __attribute__((noreturn));
#endif
