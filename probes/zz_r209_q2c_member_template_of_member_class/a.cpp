namespace acme { int x() { return 0; } }
namespace legacy { struct C { struct In { template <class U> int m(U); }; };
  template <class U> int C::In::m(U) { return 1; } }
int u() { legacy::C::In i; return i.m(1); }
