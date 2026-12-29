namespace n {
struct T;
struct T {
  T();
  ~T();
  int m = 0;
};
T::T() {}
T::~T() {}
}
namespace m { struct T { T(); }; }
struct D : n::T { D() : n::T() {} };
template <class X> struct V {};
template <> struct V<n::T> { friend struct n::T; };
int f(n::T *p) { return sizeof(struct n::T) + p->n::T::m; }
