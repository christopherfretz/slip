namespace acme { int x() { return 0; } }
namespace legacy { namespace d { template <class T> struct S; template <> struct S<int> { int f(); }; } int d::S<int>::f() { return 1; } }
