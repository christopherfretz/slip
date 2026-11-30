#include "side.h"
// WP-106 fix round 4 (SF-1, re-check d's q2l): the shape of libc++ 19's
// `__atomic/cxx_atomic_impl.h` under `_LIBCPP_HAS_C_ATOMIC_IMP`
// (`std::addressof(__a->__a_value)`, `_Atomic(_Tp) __a_value`), used the
// way `llvm/ADT/Statistic.h` uses `std::atomic` (an inline member of a
// class that is not a template). No `__typeof_unqual__` is written, so
// nothing is refused: MF2's case 1 refused `std::addressof<const volatile
// _Atomic(unsigned long)>` and its `<definition>` here. Side B respells.
namespace std {
template <class T> inline T *addressof(T &x) noexcept { return __builtin_addressof(x); }
template <class T> struct base_impl { _Atomic(T) a_value; };
template <class T> inline T cxx_load(base_impl<T> const volatile *a) {
  return __c11_atomic_load(const_cast<_Atomic(T) *>(std::addressof(a->a_value)), 0);
}
template <class T> struct atomic { base_impl<T> b; T load() const volatile { return cxx_load(&b); } };
}
#ifdef B
struct Stat { std::atomic<unsigned long int> v; unsigned long int get() const { return v.load(); } };
#else
struct Stat { std::atomic<unsigned long> v; unsigned long get() const { return v.load(); } };
#endif
