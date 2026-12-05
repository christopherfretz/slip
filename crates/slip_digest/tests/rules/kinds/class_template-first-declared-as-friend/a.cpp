struct A { template <class U> friend struct W; };
template <class U> struct W { int x = 1; };
int u() { return W<int>().x; }
