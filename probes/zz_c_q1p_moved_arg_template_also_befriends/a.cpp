namespace acme { template <class T> struct S { friend int g(T, S) { return 2; } }; int x() { return 0; } }
namespace legacy { template <class T> struct Tag { friend int g(Tag, acme::S<Tag>); }; acme::S<Tag<int>> st; Tag<int> ti; }
