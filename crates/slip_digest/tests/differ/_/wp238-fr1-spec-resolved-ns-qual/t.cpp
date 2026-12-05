// std: c++20
#include "side.h"
// review-238 Z4: resolved Specialization friend (non-template class),
// qualifier names a different namespace with a same-shaped template.
namespace acme { template <class U> int g(U); }
namespace other { template <class U> int g(U); }
namespace legacy {
struct C {
#ifdef B
  friend int ::other::g<>(C);
#else
  friend int ::acme::g<>(C);
#endif
};
}
