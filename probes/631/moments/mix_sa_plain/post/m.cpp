#include "d.h"
namespace acme{ struct E{int v;}; }
static_assert(&X<int>::m!=nullptr);
inline int yl(){ return Y<long>::m; }
inline int yi(){ return X<int>::m; }
int main(){ int i=X<int>::m, l=Y<long>::m; return i*4+l; }
