#include "d.h"
namespace legacy{ struct E{int v;}; }
int a=next(); static_assert(sizeof(int)==4); static_assert(sizeof(hit(legacy::E{}))==4); int b=next(); const int* u=&X<int>::m; int c=next(); int main(){return a*64+b*16+c*4+X<int>::m;}
