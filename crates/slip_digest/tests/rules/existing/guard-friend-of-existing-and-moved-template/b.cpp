namespace acme { template <class T> struct R; }
namespace acme { template <class T> struct S { friend int f(S, R<T>); }; S<int> si; }
namespace acme { template <class T> struct R { friend int f(S<T>, R) { return 2; } }; R<int> ri; }
