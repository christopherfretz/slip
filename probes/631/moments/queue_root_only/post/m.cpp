#include "d.h"
namespace acme{ struct E{int v;}; }
inline int yi(){ return gpI<int>(); }
int x=hit(acme::E{});
inline int yl(){ return gL<int>(); }
int main(){ int i=gI<int>(), l=gL<int>(); return i*4+l; }
