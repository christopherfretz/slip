namespace legacy { struct Tag {}; }
namespace acme { template <class T> struct S { friend int hf(S) { return 1; } friend int g(T, S) { return 2; } }; }
namespace legacy { acme::S<Tag> st; int u() { return hf(st) + g(Tag{}, st); } }
