// n: which variable was initialized, in order, two bits each: X<char>::m 0, vt<char> 1, X<int>::m 2, vt<int> 3
inline int n=0; inline int next(int i){ return n=n*4+i; }
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next(sizeof(T)/2);
template<class T> inline int vt=next(sizeof(T)/2+1);
