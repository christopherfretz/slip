#include "d.h"
namespace acme{ struct E{int v;}; }
int x=hit(acme::E{}); int a=next(); extern template struct X<int>; int c=next(); template struct X<int>; int main(){ return a*16+c*4+X<int>::m; }
