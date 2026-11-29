namespace acme { int x() { return 0; } }
namespace acme { namespace d { template <class T> struct S { int f() { return 1; } }; } template struct d::S<int>; }
