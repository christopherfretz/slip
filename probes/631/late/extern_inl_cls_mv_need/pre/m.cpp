#include "d.h"
namespace legacy{ struct E{int v;}; }
extern template struct X<int>;
int* u=&X<int>::m;
int a=next();
int c=next();
template struct X<int>;
int main(){ return a*16+c*4+X<int>::m; }
