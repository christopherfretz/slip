#include "d.h"
namespace acme { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
static_assert(!acme::C<acme::E>);
int main() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
