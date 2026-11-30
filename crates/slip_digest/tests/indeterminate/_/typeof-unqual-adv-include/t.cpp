#include "side.h"
// WP-106 FR2 adversarial sweep (Axis 1: #include across header and main TU):
// Exercises WA1 (shared ProfileId + DependentBitInt across header/main),
// WA2 (_Generic + StmtExpr in header), WA3 (_Atomic + address_space in header),
// and key-path function_disc / function_template_disc across header/main.
#include "dep.h"
template <class T> void caller_param(T *p) { hdr_param(p); }
template <class T> int caller_ret(T t) { (void)hdr_ret(t); return 0; }
template <auto F> struct FnRef {};
FnRef<&hdr_atomic> *fn_ref;
void caller_atomic() { hdr_atomic(0); }
template <class T> auto main_profile(T t) -> decltype(static_cast<T>(t));
template <class T> void caller_clean(T *p) { hdr_clean(p); }
