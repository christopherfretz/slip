#include "own.h"
inline int f() { return legacy::use(legacy::R{}); }
#include "hook.h"
int main() { return f(); }
