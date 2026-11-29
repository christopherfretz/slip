#include "side.h"
template <class Q> using UQ = __typeof_unqual__(Q);
#ifdef B
template <class T> constexpr int f() { using A = int[([] { if (true) { UQ<T> *p = nullptr; return __is_const(UQ<T>) ? 1 : 2; } return 0; }())]; return sizeof(A); }
#else
template <class T> constexpr int f() { using A = int[([] { if (true) { T *p = nullptr; return __is_const(T) ? 1 : 2; } return 0; }())]; return sizeof(A); }
#endif
