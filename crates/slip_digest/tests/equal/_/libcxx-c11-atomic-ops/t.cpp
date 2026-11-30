#include "side.h"
// WP-106 fix round 4 (SF-1 variants): `_Atomic(T)` members used through
// `std::addressof`, `fetch_add`, `load` and `store`, on plain, `volatile`
// and `const volatile` objects, as libc++ 19's C11 atomics write them. No
// `__typeof_unqual__` is written, so nothing is refused. Side B respells.
namespace std {
template <class T> inline T *addressof(T &x) noexcept { return __builtin_addressof(x); }
template <class T> struct base_impl { _Atomic(T) a_value; };
template <class T> inline T cxx_load(base_impl<T> const volatile *a) {
  return __c11_atomic_load(const_cast<_Atomic(T) *>(std::addressof(a->a_value)), 0);
}
template <class T> inline T cxx_load(base_impl<T> const *a) {
  return __c11_atomic_load(const_cast<_Atomic(T) *>(std::addressof(a->a_value)), 0);
}
template <class T> inline void cxx_store(base_impl<T> volatile *a, T v) {
  __c11_atomic_store(std::addressof(a->a_value), v, 0);
}
template <class T> inline void cxx_store(base_impl<T> *a, T v) {
  __c11_atomic_store(std::addressof(a->a_value), v, 0);
}
template <class T> inline T cxx_fetch_add(base_impl<T> volatile *a, T d) {
  return __c11_atomic_fetch_add(std::addressof(a->a_value), d, 0);
}
template <class T> inline T cxx_fetch_add(base_impl<T> *a, T d) {
  return __c11_atomic_fetch_add(std::addressof(a->a_value), d, 0);
}
template <class T> struct atomic {
  base_impl<T> b;
  T load() const volatile { return cxx_load(&b); }
  T load() const { return cxx_load(&b); }
  void store(T v) volatile { cxx_store(&b, v); }
  void store(T v) { cxx_store(&b, v); }
  T fetch_add(T d) volatile { return cxx_fetch_add(&b, d); }
  T fetch_add(T d) { return cxx_fetch_add(&b, d); }
};
}
#ifdef B
struct Counter {
  std::atomic<unsigned int> n;
  volatile std::atomic<long int> vn;
  unsigned int bump() { n.store(n.load() + 1u); return n.fetch_add(1u); }
  long int vbump() { vn.store(vn.load() + 1L); return vn.fetch_add(1L); }
};
const volatile std::atomic<int> cv{};
int read_cv() { return cv.load(); }
#else
struct Counter {
  std::atomic<unsigned> n;
  volatile std::atomic<long> vn;
  unsigned bump() { n.store(n.load() + 1u); return n.fetch_add(1u); }
  long vbump() { vn.store(vn.load() + 1L); return vn.fetch_add(1L); }
};
const volatile std::atomic<int> cv{};
int read_cv() { return cv.load(); }
#endif
