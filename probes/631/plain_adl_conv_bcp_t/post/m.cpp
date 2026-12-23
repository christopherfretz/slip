#include "d.h"
namespace acme { struct E { int v; }; }
static_assert(!C<acme::E>);
template <class T> int g() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }
int main() { return g<Tag>(); }
