namespace acme { template <class T> struct S { int f(); }; template <class T> int S<T>::f() { return 0; } }
namespace acme { struct T {}; }
namespace acme { template <> int S<acme::T>::f() { return 1; } }
