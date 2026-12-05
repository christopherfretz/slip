#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = variable(unless(is_parameter)))
namespace acme { extern int v; }
#pragma clang attribute pop
int u() { return acme::v; }
