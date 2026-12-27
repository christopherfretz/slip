template <class T> struct X { static int m; };
template <class T> int X<T>::m = 3;
int u() { return X<int>::m; }
