namespace legacy { template<class T> struct X { static int a(); }; }
int u() { return legacy::X<int>::a(); }
