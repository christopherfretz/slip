namespace legacy { template<class T> struct X { int a(void*, int); }; template<class T>  int X<T>::a(void*, int) { return 1; } }
int u() { return legacy::X<int>().a(nullptr, 0); }
