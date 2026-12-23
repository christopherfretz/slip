#include "d.h"
namespace acme{ struct E{int v;}; }
int a=next();
int f1(){ return hit(acme::E{}); }
int f2(){ return X<int>::m; }
int c=next();
int main(){ return a*16+c*4+X<int>::m; }
