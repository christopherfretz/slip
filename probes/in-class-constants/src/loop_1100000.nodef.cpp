constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
template<class T> struct X{ static const int m=f(sizeof(T)/4*1100000); };
int main(){ return 30+int(X<int>::m); }
