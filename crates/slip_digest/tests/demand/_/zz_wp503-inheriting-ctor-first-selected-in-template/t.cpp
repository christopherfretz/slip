#include "side.h"
// Review probe (WP-503, Kiln WP-5466 effect 1): the inheriting constructor of
// the concrete specialization D<int> is first selected while the class
// template H is parsed (side A) or first selected at namespace scope (side B,
// first() comes before H). Its flags must follow its class, not the ambient
// template depth, so every key both sides hold digests the same.
struct Base { const void *v; Base(const void *x) : v(x) {} };
template <class> struct D : Base { using Base::Base; };
#ifdef B
void first() { D<int> d(static_cast<const void *>(nullptr)); }
#endif
template <class T> struct H { D<int> d; H(const void *p) : d(D<int>(p)) {} };
int use(const void *p) { H<int> h(p); return 0; }
