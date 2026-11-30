#include "side.h"
// WP-106 FR1 (R04): lost_sugar_cause scans template arguments of Box<__typeof_unqual__(T)>.
template <class T> struct Box {};
template <class T> struct S { Box<__typeof_unqual__(T)> u; Box<T> plain; };
