constexpr int f(double d){ return d*1e308*10>1?3:4; }
struct X{ static const int m=f(sizeof(int)); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
