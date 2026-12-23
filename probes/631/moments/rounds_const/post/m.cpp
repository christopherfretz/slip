#include "d.h"
namespace acme{ struct E{int v;}; }
int x=hit(acme::E{});
inline int yi(){ return g2<int>(); }
inline int yl(){ return g<long>(); }
int main(){ int i=g<int>(), l=g<long>(); return i*4+l; }
