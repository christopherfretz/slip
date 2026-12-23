struct R{ int v; constexpr operator int() const{ int r=0; for(int i=0;i<v;++i) ++r; return r?3:4; } };
struct X{ static const int m=R{int(sizeof(int)/4*300000)}; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
