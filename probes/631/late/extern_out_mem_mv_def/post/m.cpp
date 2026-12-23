#include "d.h"
namespace acme{ struct E{int v;}; }
extern template int X<int>::m;
int* u=&X<int>::m;
int a=next();
int c=next();
template int X<int>::m;
int main(){ return a*16+c*4+X<int>::m; }
