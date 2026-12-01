struct A { template <class U> friend struct V; };
template <class U> struct V { int x = 1; };
int u() { return V<int>().x; }
