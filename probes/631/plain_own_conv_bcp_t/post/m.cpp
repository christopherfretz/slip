#include "d.h"
namespace acme { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
static_assert(!acme::C<acme::E>);
template <class T> int g() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }
int main() { return g<Tag>(); }
