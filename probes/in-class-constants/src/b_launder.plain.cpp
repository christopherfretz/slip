struct P{ int a; }; constexpr P pp{3};
struct X{ static const int m=__builtin_launder(&pp)->a+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
