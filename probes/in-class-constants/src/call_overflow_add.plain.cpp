constexpr int f(int n){ return 2147483647+n<0?3:4; }
struct X{ static const int m=f(sizeof(int)); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
