struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
template <class...> struct V { using type = void; };
namespace legacy { int hit(const K<int> &); }
namespace legacy { struct E { int v; }; }
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
