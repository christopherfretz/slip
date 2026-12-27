#include "clang.dep.h"
namespace legacy { struct E { }; }
static_assert(!C<legacy::E>);
int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];
int main() { return sizeof(seen) / sizeof(int); }
