constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
struct X{ static const int m=noexcept(f(300000))?3:4+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
