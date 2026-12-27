extern const int k = 7;
template <class T> struct X { static int m; };
template <class T> int X<T>::m = k;
template struct X<int>;
template struct X<long>;
