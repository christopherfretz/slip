#include "side.h"
// WP-923: `i.T::~T()` on an `int`: the front end keeps no record of the qualifier, as the object does not depend on `T` (`spelling/pseudo-destructor-qualifier`, §4.4 "Spellings", rule 11). Side B has none.
template <class T> void f(int& i) {
#ifdef B
  i.~T();
#else
  i.T::~T();
#endif
}
