// errors: yes
// std: c++20
#include "side.h"
// WP-126 FR3 (Kiln K4, probe n3, pending Kiln): as `wp126-friend-unqual-member-head-kind`,
// in a class template.
template<class T> struct O {
  template<class U> struct In;
  struct S {
    template<int U> friend struct In;
  };
};
O<int>::S s;
