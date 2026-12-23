#include "d.h"
namespace legacy{ struct E{int v;}; }
inline int y(){ int (*p)(int)=[](auto z)->int{ return X<decltype(z)>::m; }; return p(1); }
int a=next();
int c=next();
int main(){ return a*16+c*4+X<int>::m; }
