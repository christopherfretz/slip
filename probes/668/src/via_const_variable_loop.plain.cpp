constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) ++r; return r?3:4; }
const int g=f(300000);
struct X{ static const int m=g+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
