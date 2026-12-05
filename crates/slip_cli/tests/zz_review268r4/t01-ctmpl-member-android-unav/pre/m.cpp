namespace legacy { template<class T> struct X { int a() { return 1; } }; }
int u() { return legacy::X<int>().a(); }
