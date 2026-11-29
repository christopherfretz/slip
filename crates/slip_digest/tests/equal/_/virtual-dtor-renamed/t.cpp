#include "side.h"
// WP-207: explicit and implicit virtual destructors (both non-template and
// instantiated) under a valid rename of the base class (`Base` -> `Base2`).
#ifndef B
struct Base { virtual ~Base() {} };
struct ExplicitDer : Base { ~ExplicitDer() override {} };
struct ImplicitDer : Base {};
#else
struct Base2 { virtual ~Base2() {} };
struct ExplicitDer : Base2 { ~ExplicitDer() override {} };
struct ImplicitDer : Base2 {};
#endif
template <class T> struct InstDer : T {};
#ifndef B
InstDer<Base> id{};
#else
InstDer<Base2> id{};
#endif
