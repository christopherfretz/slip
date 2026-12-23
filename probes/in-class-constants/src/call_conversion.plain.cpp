struct R{ int v; constexpr operator int() const{ return v; } };
struct X{ static const int m=R{int(sizeof(int))}; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
