namespace acme { int x() { return 0; } }
namespace acme { namespace d { template <class T> struct S; template <> struct S<int> { int f(); }; } int d::S<int>::f() { return 1; } }
