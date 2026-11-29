namespace acme { template <class T> struct S { int f(); }; template <class T> int S<T>::f() { return 0; } }
namespace legacy { struct T {}; }
namespace acme { template <> int S<legacy::T>::f() { return 1; } }
