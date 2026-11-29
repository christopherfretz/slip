#include "side.h"
// WP-106 FR2 (WA1 / Kiln WP-3736): reverse-order control (g first then f). Kiln merges both into one ProfileId whose first_expr is g's typeof_unqual, so expr_dep::profile poisons the shared profile and refuses both g and f.
template <class T> auto g(T t) -> decltype(static_cast<__typeof_unqual__(T)>(t));
template <class T> auto f(T t) -> decltype(static_cast<T>(t));
