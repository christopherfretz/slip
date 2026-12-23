struct V{ double d; }; constexpr double operator+(V a,V b){ return a.d*b.d; }
struct X{ static const int m=V{1e300}+V{1e300}>sizeof(int)?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
