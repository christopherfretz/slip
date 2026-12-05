namespace legacy { template<class T> struct X { static int v; }; template<class T>  int X<T>::v = 1; }
int u() { return legacy::X<int>::v; }
