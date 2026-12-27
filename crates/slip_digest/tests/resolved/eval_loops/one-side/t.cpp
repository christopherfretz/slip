// std: c++26
// args: -freflection
#include "side.h"
// digest-kinds §11.1 property 9: A names the
// specialization and does not call it, B evaluates a call, so only B has
// the loops of the body Kiln made for it.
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
template <class T> struct It {
  const T *p;
  constexpr const T &operator*() const { return *p; }
  constexpr It &operator++() { ++p; return *this; }
};
template <class T> constexpr bool operator!=(It<T> a, It<T> b) { return a.p != b.p; }
struct Ints { using value_type = int; int d[3]; };
constexpr It<int> begin(const Ints &r) { return {r.d}; }
constexpr It<int> end(const Ints &r) { return {r.d + 3}; }
}
using namespace user;
// Both sides instantiate what the loops call.
consteval int w() {
  Ints c{{0, 3, 6}};
  std::vector<std::ranges::range_value_t<Ints &>> v;
  for (auto &&e : c) v.emplace_back(e);
  return v.data()[2] + int(v.size());
}
static_assert(w() == 9);
Ints r{{0, 3, 6}};
using U = decltype(std::meta::__kiln_reflect_constant_array(r));
#ifdef B
consteval int y() {
  Ints c{{0, 3, 6}};
  return std::meta::extract<const int *>(std::meta::__kiln_reflect_constant_array(c))[2];
}
static_assert(y() == 6);
#endif
