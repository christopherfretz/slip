#include "d.h"
namespace acme { struct E { int v; }; template <class T> concept C = requires (T t) { hit(t); }; }
template <class T> concept Two = requires (T t) { typename T::nope; } || requires (T t) { hit(t); };
int main() { return Two<acme::E> ? 50 : n; }
