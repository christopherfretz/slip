namespace legacy { template <class T> struct R; }
namespace acme { template <class T> struct S { friend int f(S, legacy::R<T>); }; S<int> si; }
namespace legacy { template <class T> struct R { friend int f(acme::S<T>, R) { return 2; } }; R<int> ri; }
