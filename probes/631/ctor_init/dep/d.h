struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
namespace legacy { }
namespace acme { inline int operator+(const Inj<int>&, int) { return 1; } }
struct A { template <class T> A(T) { } };
inline int operator+(A, int) { return 0; }
