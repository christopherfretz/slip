#include "d.h"
namespace legacy{ struct E{int v;}; }
inline int h(){ return N<1>::m; }
struct S{ int x=N<1>::m; };
inline int f(){ return N<2>::m; }
int main(){ return N<1>::m*16+N<2>::m; }
