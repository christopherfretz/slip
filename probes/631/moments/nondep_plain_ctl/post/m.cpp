#include "d.h"
namespace acme{ struct E{int v;}; }
inline int yl(){ return Y<long>::m; }
template<class T> int tn(){ return Y<int>::m; }
inline int yi(){ return Y<int>::m; }
int main(){ int i=Y<int>::m, l=Y<long>::m; return i*4+l; }
