#include "d.h"
namespace legacy{ struct E{int v;}; }
extern template struct X<int>;
int x=hit(legacy::E{});
int a=next();
template struct X<int>;
int* u=&X<int>::m;
int c=next();
int main(){ return a*16+c*4+X<int>::m; }
