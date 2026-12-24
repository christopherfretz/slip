namespace std {
struct strong_ordering {
  int v;
  static const strong_ordering less, equal, greater;
};
inline constexpr strong_ordering strong_ordering::less{-1}, strong_ordering::equal{0}, strong_ordering::greater{1};
}
template <class T> concept Plain =
    requires(T &&t) { static_cast<T &&>(t) <=> static_cast<T &&>(t); } &&
    !requires(T &&t) { operator<=>(static_cast<T &&>(t), static_cast<T &&>(t)); } &&
    !requires(T &&t) { static_cast<T &&>(t).operator<=>(static_cast<T &&>(t)); };
template <class T> constexpr int n = Plain<T> ? 7 : 50;
namespace acme { template <class T> std::strong_ordering operator<=>(T, T); }
namespace legacy {
enum S : int {};
}
int main() { return n<legacy::S>; }
