#pragma clang attribute push(__attribute__((availability(android, unavailable))), apply_to = enum)
namespace acme { enum E { e }; }
#pragma clang attribute pop
int u() { acme::E x = acme::e; return x; }
