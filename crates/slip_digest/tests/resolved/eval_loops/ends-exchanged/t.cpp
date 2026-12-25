// std: c++26
// args: -freflection
#include "side.h"
// digest-kinds §11.1 property 9: `begin` and `end` exchange their
// types, so the one `operator==` reads the two variables of the loop the
// other way round. The test is the first to name both; `++` and `*` say
// which one is the iterator.
void *operator new(decltype(sizeof 0), void *p) noexcept;
namespace std {
using size_t = decltype(sizeof 0);
template <class T> struct allocator {
  constexpr T *allocate(size_t n) { return static_cast<T *>(::operator new(n * sizeof(T))); }
  constexpr void deallocate(T *p, size_t) { ::operator delete(p); }
};
template <class T> constexpr T *construct_at(T *p, const T &v) { return ::new (static_cast<void *>(p)) T(v); }
template <class T> class vector {
  T *begin_ = nullptr, *end_ = nullptr, *cap_ = nullptr;
public:
  using value_type = T;
  constexpr vector() = default;
  vector(const vector &) = delete;
  constexpr ~vector() { if (begin_) allocator<T>().deallocate(begin_, cap_ - begin_); }
  constexpr void emplace_back(const T &v) {
    if (end_ == cap_) {
      size_t n = end_ - begin_, c = n ? 2 * n : 4;
      T *p = allocator<T>().allocate(c);
      for (size_t i = 0; i != n; ++i) std::construct_at(p + i, begin_[i]);
      if (begin_) allocator<T>().deallocate(begin_, n);
      begin_ = p; end_ = p + n; cap_ = p + c;
    }
    std::construct_at(end_, v); ++end_;
  }
  constexpr const T *data() const { return begin_; }
  constexpr size_t size() const { return end_ - begin_; }
  constexpr const T *begin() const { return begin_; }
  constexpr const T *end() const { return end_; }
};
template <class T> struct remove_ref { using type = T; };
template <class T> struct remove_ref<T &> { using type = T; };
template <class T> struct remove_ref<T &&> { using type = T; };
namespace ranges {
template <class R> using range_value_t = typename remove_ref<R>::type::value_type;
}
namespace meta {
using info = decltype(^^int);
template <class T> consteval T extract(info r);
template <class R> consteval info __kiln_reflect_constant_array(R &&r);
}
}
namespace user {
struct End;
struct It {
  const int *p;
  constexpr const int &operator*() const { return *p; }
  constexpr It &operator++() { ++p; return *this; }
};
struct End {
  const int *p;
  constexpr const int &operator*() const { return *p; }
  constexpr End &operator++() { ++p; return *this; }
};
constexpr bool operator==(It a, End b) { return a.p == b.p; }
struct Ints { using value_type = int; int d[3]; };
#ifdef B
constexpr End begin(const Ints &r) { return {r.d}; }
constexpr It end(const Ints &r) { return {r.d + 3}; }
#else
constexpr It begin(const Ints &r) { return {r.d}; }
constexpr End end(const Ints &r) { return {r.d + 3}; }
#endif
}
using namespace user;
consteval int x() {
  Ints c{{0, 3, 6}};
  return std::meta::extract<const int *>(std::meta::__kiln_reflect_constant_array(c))[2];
}
static_assert(x() == 6);
