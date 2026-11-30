#include "side.h"
// WP-106 item 4: qualified vs using template name in CTAD profile (`write_template_name`).
namespace n { template <class T> struct A { A(T); }; } using n::A;
#ifdef B
template <class T> auto f(T t) -> decltype(A(t));
#else
template <class T> auto f(T t) -> decltype(n::A(t));
#endif
