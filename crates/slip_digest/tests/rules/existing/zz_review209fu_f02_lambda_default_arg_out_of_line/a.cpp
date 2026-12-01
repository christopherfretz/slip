namespace acme { int x() { return 0; } }
namespace legacy { struct C { int f(int (*q)()); }; }
namespace legacy { int C::f(int (*q)() = [] { return 1; }) { return q(); } }
