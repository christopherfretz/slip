namespace bn { struct B {}; }
namespace tn { template <class T> struct W { struct N : bn::B {}; }; }
namespace bn { int f(void*); }
tn::W<int>::N* np;
int u = f(np);
