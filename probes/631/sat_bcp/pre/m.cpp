#include "d.h"
namespace legacy { struct E : B { int v; }; }
static_assert(S<legacy::E>);
int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
