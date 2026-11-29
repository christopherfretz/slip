namespace acme { int x() { return 0; } }
namespace legacy { struct C { template <class T> struct In; }; template <class T> struct C::In { int v; }; template <class T> struct C::In<T*> { int w; }; }
int u() { legacy::C::In<int> a{1}; legacy::C::In<int*> b{2}; return a.v + b.w; }
