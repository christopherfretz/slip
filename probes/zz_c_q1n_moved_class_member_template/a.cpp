namespace acme { struct E {}; template <class T> struct X { friend int xf(X) { return 0; } }; }
namespace legacy { struct C { template <class T> struct N { friend int nf(N) { return 3; } }; }; C::N<acme::E> cn; acme::X<C::N<acme::E>> xc; }
int u() { return nf(legacy::cn) + xf(legacy::xc); }
