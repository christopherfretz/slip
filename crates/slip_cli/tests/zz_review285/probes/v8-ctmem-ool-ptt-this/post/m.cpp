namespace acme { template<class T> struct X { int a(void*, int); }; template<class T> __attribute__((pointer_with_type_tag(mpi,1,2))) int X<T>::a(void*, int) { return 1; } }
int u() { return acme::X<int>().a(nullptr, 0); }
