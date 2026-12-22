template <class T, int N> struct P;
template <class T> struct P<T *, 1 + 2> { T m; };
template <class T, int N> int v = 0;
template <class T> int v<T, sizeof(T)> = 1;
