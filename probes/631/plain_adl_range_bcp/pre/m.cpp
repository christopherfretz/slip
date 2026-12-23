#include "d.h"
namespace legacy { struct E { int v; }; }
static_assert(!C<legacy::E>);
int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
