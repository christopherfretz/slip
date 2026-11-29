#include "side.h"
// WP-207 adversarial variant (explicit specialisation): an explicit
// specialisation overriding a base virtual method stays equal under a valid
// rename of the parameter type (`Base::X` -> `Base::Z`).
struct Base {
#ifndef B
  struct X { int m; };
#else
  struct Z { int m; };
#endif
};
struct I {
#ifndef B
  virtual int g(Base::X *) const { return 1; }
#else
  virtual int g(Base::Z *) const { return 1; }
#endif
};
template <class T> struct ES : I {};
template <> struct ES<int> : I {
#ifndef B
  int g(Base::X *) const override { return 2; }
#else
  int g(Base::Z *) const override { return 2; }
#endif
};
ES<int> es{};
