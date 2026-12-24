struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
template <class...> struct V { using type = void; };
namespace acme { int hit(const K<int> &); struct E { int v; }; }
#define VALUE constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x; int main() { return value; }
