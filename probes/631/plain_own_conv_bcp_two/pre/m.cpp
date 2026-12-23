#include "d.h"
namespace legacy { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
static_assert(!legacy::C<legacy::E>);
int k() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
int z = sizeof(Inj<int>);
int main() { return k(); }
