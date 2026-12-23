#include "d.h"
namespace legacy { struct E { int v; }; }
static_assert(!C<legacy::E>);
template <class T, int = flag(T{})> int p(int) { return 50; }
template <class T> int p(...) { return 7; }
int main() { return p<Tag>(0); }
