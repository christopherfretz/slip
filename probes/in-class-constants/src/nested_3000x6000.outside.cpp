constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) for(int j=0;j<6000;++j) r^=1; return r?4:3; }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f(sizeof(T)/4*3000);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
