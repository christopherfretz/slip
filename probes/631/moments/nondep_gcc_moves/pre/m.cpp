#include "d.h"
namespace legacy{ struct E{int v;}; }
template<class T> int tn(){ return X<int>::m; }
inline int yl(){ return X<long>::m; }
inline int yi(){ return X<int>::m; }
int main(){ int i=X<int>::m, l=X<long>::m; return i*4+l; }
