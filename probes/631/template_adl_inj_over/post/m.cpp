#include "d.h"
namespace acme { struct E { int v; }; }
static_assert(!C<acme::E>);
template <class T, int = flag(T{})> int p(int) { return 50; }
template <class T> int p(...) { return 7; }
int main() { return p<Tag>(0); }
