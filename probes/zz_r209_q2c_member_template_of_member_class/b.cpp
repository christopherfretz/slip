namespace acme { int x() { return 0; } }
namespace acme { struct C { struct In { template <class U> int m(U); }; };
  template <class U> int C::In::m(U) { return 1; } }
int u() { acme::C::In i; return i.m(1); }
