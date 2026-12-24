struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
namespace acme { int hit(const K<int> &); }
template <class T> constexpr char (&h(...))[7];
template <class T> constexpr char (&h(int, char (*)[noexcept(miss(T()) + hit(T())) + 1] = 0))[9];
