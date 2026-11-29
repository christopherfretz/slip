#include "side.h"
_Atomic int g;
using CI = __typeof_unqual__(const int);
template <class T> struct X { int m; };
template <> struct X<int> { int n; };
int marker =
#ifdef B
 1;
#else
 0;
#endif
