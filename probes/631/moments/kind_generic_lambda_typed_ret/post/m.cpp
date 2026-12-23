#include "d.h"
namespace acme{ struct E{int v;}; }
inline int y(){ auto l=[](auto z)->int{ return X<decltype(z)>::m; }; return l(1); }
int a=next();
int c=next();
int main(){ return a*16+c*4+X<int>::m; }
