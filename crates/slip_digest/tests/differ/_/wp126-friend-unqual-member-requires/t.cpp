// std: c++20
#include "side.h"
// WP-126 FR2 (WA / Kiln K4, pending Kiln): unqualified friend class template
// naming a member template of an enclosing class has its own head (including
// its requires-clause) discarded unchecked by Kiln (`kiln_sema/src/decl.rs:11301`,
// `:11315-11331`).
template<class T> concept C = sizeof(T) == 4;
struct O {
  template<class U> struct In;
  struct S {
#ifdef B
    template<class U> requires C<U> friend struct In;
#else
    template<class U> friend struct In;
#endif
  };
};
