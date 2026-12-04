#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = function)
namespace acme { int a(); }
#pragma clang attribute pop
namespace acme { int a() { return 1; } }
int u() { return acme::a(); }
