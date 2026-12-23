#include "d.h"
namespace acme{ struct E{int v;}; }
int x=hit(acme::E{});
inline int yi(){ return gpI<int>(); }
inline int yl(){ return gL<int>(); }
int main(){ int i=gI<int>(), l=gL<int>(); return i*4+l; }
