struct R{ int v; constexpr R(int n):v(0){ for(int i=0;i<n;++i) ++v; } };
struct X{ static const int m=R(sizeof(int)/4*300000).v?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
