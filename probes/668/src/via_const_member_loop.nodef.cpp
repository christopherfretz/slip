constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
template<class T> struct N{ static const int v=f(sizeof(T)/4*300000); };
template<class T> const int N<T>::v;
template<class T> struct X{ static const int m=N<T>::v+0; };
int main(){ return 30+int(X<int>::m); }
