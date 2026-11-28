#include "dep.h"
namespace acme { int x() { return 1; } }
namespace legacy {
  namespace inner {
    template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
  }
}
int u(acme::Dep *) { return acme::x(); }
