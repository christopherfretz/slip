#include "d.h"
namespace acme { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
static_assert(!acme::C<acme::E>);
char ov(G);
int main() { return Ov<G>::v; }
