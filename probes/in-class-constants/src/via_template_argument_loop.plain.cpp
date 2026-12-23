constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
template<int I> struct N{ static const int v=I; };
struct X{ static const int m=N<f(sizeof(int)/4*300000)>::v; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
