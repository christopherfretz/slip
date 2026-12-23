#include "d.h"
namespace legacy{ struct E{int v;}; }
template struct X<int>; int a=next(); int c=next(); int main(){ return a*16+c*4+X<int>::m; }
