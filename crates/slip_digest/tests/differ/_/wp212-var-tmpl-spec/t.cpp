#include "side.h"
// WP-212: variable template specialisation as reference NTTP: v<int> vs v<long>.
template <class T> int v = 0;
template <int& r> int ei() { return 0; }
#ifdef B
template int ei<v<long>>();
#else
template int ei<v<int>>();
#endif
