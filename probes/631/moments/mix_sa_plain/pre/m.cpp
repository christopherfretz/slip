#include "d.h"
namespace legacy{ struct E{int v;}; }
inline int yl(){ return Y<long>::m; }
static_assert(&X<int>::m!=nullptr);
inline int yi(){ return X<int>::m; }
int main(){ int i=X<int>::m, l=Y<long>::m; return i*4+l; }
