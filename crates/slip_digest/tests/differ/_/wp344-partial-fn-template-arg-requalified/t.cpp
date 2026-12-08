#include "side.h"
// WP-344 known limit (digest §3.2, §3.4): a function template-id with
// dependent arguments in a partial specialisation's argument. It is an
// overload set (and, unqualified, open to argument-dependent lookup):
// Kiln binds no template at the definition, its written-reference entry
// stays `DEPENDENT` with no entity (Kiln spec/ast.md §18.5), and Slip
// looks nothing up. The key holds the name as Kiln's profile does, with
// its qualifier, so the requalified spelling is another key: the pair
// fails closed until Kiln records an entity for the name.
namespace N {
template <class T> T g(T);
template <class T, class E = void> struct S {};
#ifdef B
template <class T> struct S<T, decltype(::N::g<T>(T()))> { using U = T; };
#else
template <class T> struct S<T, decltype(g<T>(T()))> { using U = T; };
#endif
}
