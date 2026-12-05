#pragma clang attribute push(__attribute__((unavailable)), apply_to = variable(is_global))
namespace acme { extern int v; }
#pragma clang attribute pop
int u() { return acme::v; }
