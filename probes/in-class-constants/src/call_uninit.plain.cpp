constexpr int f(int n){ int a[2]={1,2}; return a[n]*0+3; }
struct X{ static const int m=f(sizeof(int)); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
