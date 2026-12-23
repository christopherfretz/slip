#include "d.h"
namespace legacy{ struct E{int v;}; }
int x=hit(legacy::E{});
int a=next();
int* u=&X<int>::m;
extern template struct X<int>;
int c=next();
template struct X<int>;
int main(){ return a*16+c*4+X<int>::m; }
