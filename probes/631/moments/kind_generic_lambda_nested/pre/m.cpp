#include "d.h"
namespace legacy{ struct E{int v;}; }
inline int y(){ auto l=[](auto z){ return [](auto q){ return X<decltype(q)>::m; }(z); }; return l(1); }
int a=next();
int c=next();
int main(){ return a*16+c*4+X<int>::m; }
