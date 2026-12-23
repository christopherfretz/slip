struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
namespace legacy { inline int hit(int*) { return 1; } }
namespace acme { inline int hit(int, const Inj<int>&) { return 1; } inline int hit(const Inj<int>&) { return 1; } }
