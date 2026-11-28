#include "dep.h"
namespace acme {
  int x() { return 1; }
  template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
}
namespace legacy {
  int k() { return 5; }
}
template <class T> int call_r1(T t) { return acme::h(t); }
namespace r2_user { using namespace legacy; }
int u(acme::Dep *) { return acme::x(); }
