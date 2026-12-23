struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
template <class T> concept S = requires (T t) { hit(t); };
namespace legacy { }
namespace acme { inline int hit(const Inj<int>&) { return 1; } }
struct B { }; inline int hit(B) { return 0; }
