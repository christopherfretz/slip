#include "side.h"
#include <atomic>
std::atomic<int> a;
template <class T> using UQT = __typeof_unqual__(T);
template <class T> struct X { int m; };
template <> struct X<int> { int n; };
int marker =
#ifdef B
 1;
#else
 0;
#endif
