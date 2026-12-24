namespace std {
struct strong_ordering {
  int v;
  static const strong_ordering less, equal, greater;
  constexpr bool operator==(const strong_ordering &) const = default;
};
inline constexpr strong_ordering strong_ordering::less{-1}, strong_ordering::equal{0}, strong_ordering::greater{1};
}
template <class T> struct W {
  T t;
  std::strong_ordering operator<=>(const W &) const requires(!requires(T t) { hit(t); }) = default;
};
namespace acme { template <class T> int hit(T); }
namespace legacy {
struct S { std::strong_ordering operator<=>(const S &) const = default; };
}
template <class T> constexpr int pick() { if constexpr (requires(W<T> w) { w == w; }) return 7; else return 50; }
int main() { return pick<legacy::S>(); }
