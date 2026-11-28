#include "dep.h"
namespace acme {
  int k() { return 1; }
  int g() { return 2; }
  template <class T> auto x(T t) -> decltype([] { return 1; }(), t.size());
}
template <class T> auto o(T t) -> decltype(acme::x(t));
int u(acme::Dep *) { return acme::k() + acme::g(); }
