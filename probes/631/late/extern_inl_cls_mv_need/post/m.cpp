#include "d.h"
namespace acme{ struct E{int v;}; }
extern template struct X<int>;
int a=next();
int* u=&X<int>::m;
int c=next();
template struct X<int>;
int main(){ return a*16+c*4+X<int>::m; }
