constexpr int operator""_f(long double d){ return d*1e4931L*10>1?3:4; }
struct X{ static const int m=1.0_f+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
