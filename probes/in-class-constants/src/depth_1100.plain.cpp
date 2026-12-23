constexpr int f(int n){ return n==1?3:f(n-1); }
struct X{ static const int m=f(sizeof(int)/4*1100); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
