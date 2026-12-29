#include "side.h"
// WP-923: `p->N::Y<T>::~Y()`: the front end keeps no record of a qualifier that begins with a namespace (`spelling/pseudo-destructor-qualifier`, §4.4 "Spellings", rule 11). Side B has the class alone.
namespace N { template <class T> struct Y { ~Y() { } }; }
using N::Y;
template <class T> void f(N::Y<T>* p) {
#ifdef B
  p->Y<T>::~Y();
#else
  p->N::Y<T>::~Y();
#endif
}
