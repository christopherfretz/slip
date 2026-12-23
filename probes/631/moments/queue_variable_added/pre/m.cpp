#include "d.h"
namespace legacy{ struct E{int v;}; }
int x=hit(legacy::E{});
inline int yi(){ return gpI<int>(); }
inline int yl(){ return gL<int>(); }
int main(){ int i=gI<int>(), l=gL<int>(); return i*4+l; }
