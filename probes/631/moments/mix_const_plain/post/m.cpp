#include "d.h"
namespace acme{ struct E{int v;}; }
inline int yi(){ return X<int>::m; }
inline int yl(){ return Y<long>::m; }
int main(){ int i=X<int>::m, l=Y<long>::m; return i*4+l; }
