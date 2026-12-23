#include "d.h"
namespace acme{ struct E{int v;}; }
inline int f(){ return N<2>::m; }
inline int h(){ return N<1>::m; }
int main(){ return N<1>::m*16+N<2>::m; }
