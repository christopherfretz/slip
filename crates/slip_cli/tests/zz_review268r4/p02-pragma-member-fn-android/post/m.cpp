#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = function(is_member))
namespace acme { struct S { static int a() { return 1; } }; }
#pragma clang attribute pop
int u() { return acme::S::a(); }
