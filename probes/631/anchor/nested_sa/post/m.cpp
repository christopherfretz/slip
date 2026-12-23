#include "d.h"
namespace acme{ struct E{int v;}; }
struct O{ static inline int p=next(); struct I{ static inline int q=next(); }; static_assert(&X<int>::m!=nullptr); static inline int r=next(); };
int main(){ return O::p*64+O::I::q*16+O::r*4+X<int>::m; }
