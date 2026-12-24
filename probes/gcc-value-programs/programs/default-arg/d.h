struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> constexpr char (&h(...))[7];
template <class T, class U = decltype(miss(T()) + hit(T()))> constexpr char (&h(int))[9];
