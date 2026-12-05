namespace legacy { template<class T> struct X; template<> struct X<int> { int a(); };  int X<int>::a() { return 1; } }
int u() { return legacy::X<int>().a(); }
