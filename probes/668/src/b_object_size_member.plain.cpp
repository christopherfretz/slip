struct O{ char a[3]; }; constexpr O oo{};
struct X{ static const int m=__builtin_object_size(oo.a,1)+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
