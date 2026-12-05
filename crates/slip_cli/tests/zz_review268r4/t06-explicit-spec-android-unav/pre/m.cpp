namespace legacy { template<class T> struct X { int x = 1; }; template<> struct X<int> { int x = 1; }; }
int u() { return legacy::X<int>().x; }
