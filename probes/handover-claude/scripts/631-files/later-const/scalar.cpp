extern const int k;
template <class T> struct X { static int m; };
template <class T> int X<T>::m = k;
int *early() { return &X<int>::m; }
template struct X<int>;
extern const int k = 7;
template struct X<long>;
int *late() { return &X<long>::m; }
