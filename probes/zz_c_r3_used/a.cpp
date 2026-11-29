namespace legacy { template <class T> struct R; }
namespace acme { template <class T> struct S { friend int f(S, legacy::R<T>) { return 1; } }; S<int> si; }
namespace legacy { template <class T> struct R { friend int f(acme::S<T>, R); }; R<int> ri; }
namespace acme { int u() { return 1; } }
