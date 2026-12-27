#include "clang.h"
namespace acme { struct E { int v; }; }
static_assert(!C<acme::E>);
int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];
int main() { return sizeof(seen) / sizeof(int); }
