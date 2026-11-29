namespace other {
template <class T>
struct Wrap {
  int v;
};
template <int N, class T>
struct Deep {
  using type = typename Deep<N - 1, Wrap<T>>::type;
};
template <class T>
struct Deep<0, T> {
  using type = T;
};
}
namespace legacy {
struct Tag {};
constexpr int operator+(other::Deep<66, Tag>::type a, int b) { return a.v + b; }
}
constexpr int g() {
  other::Deep<66, legacy::Tag>::type x{2};
  return x + 3;
}
static_assert(g() == 5);
