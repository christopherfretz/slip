constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
template<class T> struct X{ static const int m=sizeof(T)==4?3:f(300000); };
int main(){ return 30+int(X<int>::m); }
