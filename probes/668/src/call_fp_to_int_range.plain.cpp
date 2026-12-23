constexpr int f(double d){ return int(d*1e10)==5?4:3; }
struct X{ static const int m=f(sizeof(int)); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
