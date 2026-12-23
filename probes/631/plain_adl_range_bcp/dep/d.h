struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
template <class T> concept C = requires (T t) { begin(t); };
namespace legacy { }
namespace acme { inline int begin(const Inj<int>&) { return 1; } }
