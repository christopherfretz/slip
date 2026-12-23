constexpr int f(int n){ int r=0; for(int i=0;i<n;++i) for(int j=0;j<6000;++j) r^=1; return r?4:3; }
struct X{ static const int m=f(sizeof(int)/4*3000); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
