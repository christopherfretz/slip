namespace acme { int x() { return 0; } }
namespace acme { struct C { template <class T> struct In; }; template <class T> struct C::In { int v; }; template <class T> struct C::In<T*> { int w; }; }
int u() { acme::C::In<int> a{1}; acme::C::In<int*> b{2}; return a.v + b.w; }
