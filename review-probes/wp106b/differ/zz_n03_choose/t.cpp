#include "side.h"
template <class T> using U = __typeof_unqual__(T);
#ifdef B
template <class T> auto g(T t) -> decltype(__builtin_choose_expr(1, (U<T> *)0, 0));
#else
template <class T> auto g(T t) -> decltype(__builtin_choose_expr(1, (T *)0, 0));
#endif
