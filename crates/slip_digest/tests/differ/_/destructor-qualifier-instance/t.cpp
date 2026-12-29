#include "side.h"
// WP-923: `p->Q::~Q()` in a template, where `Q` names another base of the object: the template has the qualifier as written, and the instance the class it names.
struct W1 { int a; ~W1() { } };
struct W2 { int b; ~W2() { } };
struct D : W1, W2 { };
#ifdef B
typedef W2 Q;
#else
typedef W1 Q;
#endif
template <class T> void f(T* p) { p->Q::~Q(); }
void u(D* d) { f(d); }
