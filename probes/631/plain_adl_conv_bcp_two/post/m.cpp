#include "d.h"
namespace acme { struct E { int v; }; }
static_assert(!C<acme::E>);
int k() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
int z = sizeof(Inj<int>);
int main() { return k(); }
