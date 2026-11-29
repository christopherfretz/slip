#include "side.h"
// WP-106 fix round 4 (mutant SW-M1): K2 alone, with no `_Atomic` or
// address space in the unit, so the scan decides and the whole-TU refusal
// does not apply. Kiln reads the written return type `U<T>` of `h` as `T`
// (clang: `int` for `T = const int`), and `caller` names `h` through a key
// built from that return type (`keys.rs`), so `caller` is refused too.
// `clean` and `clean_caller` are not.
template <class T> using U = __typeof_unqual__(T);
template <class T> U<T> h(T);
template <class T> int caller(T t) { (void)h(t); return 0; }
template <class T> T clean(T);
template <class T> int clean_caller(T t) { (void)clean(t); return 0; }
#ifdef PROOF
static_assert(__is_same(decltype(h(static_cast<const int>(0))), int));
#endif
