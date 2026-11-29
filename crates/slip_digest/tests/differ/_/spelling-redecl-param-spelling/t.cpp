#include "side.h"
// §4.4 "Spellings", rule 13 (WP-122): a parameter's instantiation-dependent
// spelling appears only on the forward declaration while the definition writes
// the evaluated value; adding an overload before the forward declaration
// changes the template's unit.
template<int N> struct Bq {};
int f(int);
#ifdef B
void f(long);
#endif
template<class T> void g(T t, Bq<sizeof(sizeof(f(t)))> *);
template<class T> void g(T t, Bq<8> *) {}
