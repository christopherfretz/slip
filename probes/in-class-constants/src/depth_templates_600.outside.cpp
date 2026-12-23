template<int N> constexpr int f(){ if constexpr(N==0) return 3; else return f<N-1>(); }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f<sizeof(T)*150>();
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
