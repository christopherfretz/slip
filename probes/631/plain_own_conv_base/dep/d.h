struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
template <class T> struct Der : Inj<T> { };
namespace legacy { inline int hit(int*) { return 1; } }
namespace acme { inline int hit(const Der<int>&) { return 1; } }
