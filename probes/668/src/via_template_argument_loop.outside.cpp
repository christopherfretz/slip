constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
template<int I> struct N{ static const int v=I; };
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=N<f(sizeof(T)/4*300000)>::v;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
