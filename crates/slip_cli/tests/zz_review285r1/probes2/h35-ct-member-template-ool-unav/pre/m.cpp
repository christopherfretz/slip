namespace legacy { template<class T> struct X { template<class U> int a(); }; template<class T> template<class U>  int X<T>::a() { return 1; } }
int u() { return legacy::X<int>().a<int>(); }
