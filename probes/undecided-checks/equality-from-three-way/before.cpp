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
  std::strong_ordering operator<=>(const W &) const requires(sizeof(T) > 0) = default;
};
namespace legacy {
struct S { std::strong_ordering operator<=>(const S &) const = default; };
}
int main() { return W<legacy::S>{} == W<legacy::S>{} ? 0 : 1; }
