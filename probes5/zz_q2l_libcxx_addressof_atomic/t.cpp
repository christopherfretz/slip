#include "side.h"
// The shape of libc++ 19 __atomic/cxx_atomic_impl.h under _LIBCPP_HAS_C_ATOMIC_IMP
// (std::addressof(__a->__a_value), _Atomic(_Tp) __a_value), used the way
// llvm/ADT/Statistic.h uses std::atomic (an inline non-template member).
namespace std {
template <class T> inline T *addressof(T &x) noexcept { return __builtin_addressof(x); }
template <class T> struct base_impl { _Atomic(T) a_value; };
template <class T> inline T cxx_load(base_impl<T> const volatile *a) {
  return __c11_atomic_load(const_cast<_Atomic(T) *>(std::addressof(a->a_value)), 0);
}
template <class T> struct atomic { base_impl<T> b; T load() const volatile { return cxx_load(&b); } };
}
struct Stat { std::atomic<unsigned long> v; unsigned long get() const { return v.load(); } };
int marker =
#ifdef B
 1;
#else
 0;
#endif
