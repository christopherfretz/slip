namespace acme { template <class T> struct R; }
namespace acme { template <class T> struct S { friend int f(S, R<T>) { return 1; } }; S<int> si; }
namespace acme { template <class T> struct R { friend int f(S<T>, R); }; R<int> ri; }
namespace acme { int u() { return f(si, ri); } }
