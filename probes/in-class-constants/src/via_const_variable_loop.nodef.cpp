constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
const int g=f(300000);
template<class T> struct X{ static const int m=g+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
