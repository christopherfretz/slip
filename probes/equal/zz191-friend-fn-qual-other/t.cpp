#include "side.h"
struct S;
namespace n { void h(S *); }
namespace m { void h(S *); }
struct S {
#ifdef B
    friend void m::h(S *);
#else
    friend void n::h(S *);
#endif
    int x;
};
