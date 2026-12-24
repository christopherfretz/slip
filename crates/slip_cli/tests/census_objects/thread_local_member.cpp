int f();
template <class T> struct X { static thread_local int m; };
template <class T> thread_local int X<T>::m = f();
int u() { return X<int>::m; }
