#pragma clang attribute push(__attribute__((reinitializes)), apply_to = function)
namespace acme { int a() { return 1; } }
#pragma clang attribute pop
int u() { return acme::a(); }
