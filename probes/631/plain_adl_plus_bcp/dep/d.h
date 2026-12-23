struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
template <class T> concept C = requires (T t) { t + 1; };
namespace legacy { }
namespace acme { inline int operator+(const Inj<int>&, int) { return 1; } }
