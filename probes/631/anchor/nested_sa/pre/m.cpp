#include "d.h"
namespace legacy{ struct E{int v;}; }
struct O{ static inline int p=next(); static_assert(&X<int>::m!=nullptr); struct I{ static inline int q=next(); }; static inline int r=next(); };
int main(){ return O::p*64+O::I::q*16+O::r*4+X<int>::m; }
