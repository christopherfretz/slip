namespace legacy { template<class T> struct X; template<class T> struct X<T*> { int a(); }; template<class T>  int X<T*>::a() { return 1; } }
int u() { return legacy::X<int*>().a(); }
