#include "d.h"
namespace acme { struct E { int v; }; }
static_assert(!C<acme::E>);
template <class T> int g() { if constexpr (requires { typename eif<(flag(T{}), true)>::type; }) return 50; else return 7; }
int main() { return g<Tag>(); }
