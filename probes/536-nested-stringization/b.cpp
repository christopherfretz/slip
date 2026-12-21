#include "t.h"
template<class T> int use(T x){ return OUTER(x, 1); }
template int use<int>(int);
