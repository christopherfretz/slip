#pragma clang attribute push(__attribute__((availability(android, introduced=31))), apply_to = function)
namespace acme { int a(); }
#pragma clang attribute pop
int u() { return acme::a(); }
