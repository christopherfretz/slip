namespace legacy { struct X { template<class T>  int a() { return 1; } }; }
int u() { return legacy::X().a<int>(); }
