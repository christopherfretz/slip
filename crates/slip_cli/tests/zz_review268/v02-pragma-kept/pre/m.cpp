#pragma GCC visibility push(hidden)
namespace legacy { int f() { return 1; } }
#pragma GCC visibility pop
int u() { return legacy::f(); }
