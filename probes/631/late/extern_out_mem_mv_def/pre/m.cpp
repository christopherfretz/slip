#include "d.h"
namespace legacy{ struct E{int v;}; }
extern template int X<int>::m;
int* u=&X<int>::m;
int a=next();
template int X<int>::m;
int c=next();
int main(){ return a*16+c*4+X<int>::m; }
