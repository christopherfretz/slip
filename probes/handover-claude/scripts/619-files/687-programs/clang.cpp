#include "clang.h"
namespace legacy { struct E { int v; }; }
static_assert(!C<legacy::E>);
int seen[__builtin_constant_p(flag(Tag{})) ? 50 : 7];
int main() { return sizeof(seen) / sizeof(int); }
