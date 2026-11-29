namespace acme { template <class T> struct R; }
namespace acme { template <class T> struct S { friend int f(S, R<T>) { return 1; } }; S<int> si; int x() { return 0; } }
namespace acme { template <class T> struct R { friend int f(S<T>, R); }; R<int> ri; }
