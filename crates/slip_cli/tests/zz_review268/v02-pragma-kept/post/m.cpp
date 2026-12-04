#pragma GCC visibility push(hidden)
namespace acme { int f() { return 1; } }
#pragma GCC visibility pop
int u() { return acme::f(); }
