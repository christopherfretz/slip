#include "d.h"
namespace acme { struct E : B { int v; }; }
static_assert(S<acme::E>);
int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
