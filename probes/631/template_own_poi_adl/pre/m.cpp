#include "d.h"
namespace legacy { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
static_assert(!legacy::C<legacy::E>);
char ov(G);
int main() { return Ov<G>::v; }
