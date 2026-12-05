namespace legacy { template<class T> struct X { int a(); }; }
int u() { return legacy::X<int>().a(); }
