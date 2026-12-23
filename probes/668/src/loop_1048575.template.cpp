constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
template<class T> struct X{ static const int m=f(sizeof(T)/4*1048575); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
