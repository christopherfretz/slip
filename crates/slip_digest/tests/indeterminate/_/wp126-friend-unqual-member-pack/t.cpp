// errors: yes
// std: c++20
#include "side.h"
// WP-126 FR3 (Kiln K4, probe n4, pending Kiln): a pack against no pack.
struct O {
  template<class... U> struct In;
  struct S {
    template<class U> friend struct In;
  };
};
