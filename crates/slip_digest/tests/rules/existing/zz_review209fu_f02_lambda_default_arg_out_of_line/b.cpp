namespace acme { int x() { return 0; } }
namespace acme { struct C { int f(int (*q)()); }; }
namespace acme { int C::f(int (*q)() = [] { return 1; }) { return q(); } }
