struct R{ int v; constexpr R(int n):v(0){ for(int i=0;i<n;++i) ++v; } };
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=R(sizeof(T)/4*300000).v?3:4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
