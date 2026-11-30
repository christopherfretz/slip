#include "side.h"
// WP-106 FR2 (WA1 / o3_pos1 / Kiln WP-3736): 3 units sharing poisoned ProfileId are all indeterminate, independent of unit order.
template <class T> auto g1(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));
template <class T> auto g2(T t) -> decltype(static_cast<T>(t));
template <class T> auto g3(T t) -> decltype(static_cast<T>(t));
