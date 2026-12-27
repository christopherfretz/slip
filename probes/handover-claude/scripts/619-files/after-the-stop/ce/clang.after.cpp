#include "clang.dep.h"
namespace acme { struct E { }; }
static_assert(!C<acme::E>);
int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];
int main() { return sizeof(seen) / sizeof(int); }
