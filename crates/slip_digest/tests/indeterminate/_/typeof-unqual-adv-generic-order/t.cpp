#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 6: reversed _Generic association order):
// `default` arm FIRST vs LAST, for both type-control and expr-control, with
// typeof_unqual in association type, in default arm expr, and in control type.
template <class T> using U = __typeof_unqual__(T);
template <class T> auto gen_def_first_expr(T t) -> decltype(_Generic(t, default: 2.0, U<T>: 1));
template <class T> auto gen_def_first_type(T) -> decltype(_Generic(U<T>, default: 2.0, int: 1));
auto gen_def_first_nondep_assoc(int t) -> decltype(_Generic(t, default: 2.0, __typeof_unqual__(_Atomic int): 1));
auto gen_def_first_nondep_expr(int t) -> decltype(_Generic(t, default: static_cast<__typeof_unqual__(_Atomic int) *>(0), int: static_cast<void *>(0)));
template <class T> auto gen_def_first_clean(T t) -> decltype(_Generic(t, default: 2.0, T: 1));
template <class T> auto gen_def_first_type_clean(T) -> decltype(_Generic(T, default: 2.0, int: 1));
