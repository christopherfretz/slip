#include "d.h"
namespace legacy { struct E { int v; }; }
static_assert(!C<legacy::E>);
template <class T> int g() { if constexpr (requires { typename eif<(flag(T{}), true)>::type; }) return 50; else return 7; }
int main() { return g<Tag>(); }
