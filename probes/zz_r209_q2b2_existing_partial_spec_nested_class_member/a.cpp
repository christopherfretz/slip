namespace acme { template <class T> struct S {}; template <class T> struct S<T*> { struct In { int f(); }; };
  template <class T> int S<T*>::In::f() { return 1; } }
namespace legacy { int y() { return 0; } }
int u() { acme::S<int*>::In i; return i.f(); }
