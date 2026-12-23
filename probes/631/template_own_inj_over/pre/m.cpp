#include "d.h"
namespace legacy { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
static_assert(!legacy::C<legacy::E>);
template <class T, int = flag(T{})> int p(int) { return 50; }
template <class T> int p(...) { return 7; }
int main() { return p<Tag>(0); }
