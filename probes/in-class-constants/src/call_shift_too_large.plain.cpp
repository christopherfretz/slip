constexpr int f(int n){ return (1<<n)*0+3; }
struct X{ static const int m=f(sizeof(int)*8); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
