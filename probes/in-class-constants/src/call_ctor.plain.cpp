struct R{ int v; constexpr R(int n):v(n){} };
struct X{ static const int m=R(sizeof(int)).v; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
