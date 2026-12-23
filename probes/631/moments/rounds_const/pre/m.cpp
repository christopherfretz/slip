#include "d.h"
namespace legacy{ struct E{int v;}; }
int x=hit(legacy::E{});
inline int yi(){ return g2<int>(); }
inline int yl(){ return g<long>(); }
int main(){ int i=g<int>(), l=g<long>(); return i*4+l; }
