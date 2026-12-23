struct X{ static const int m=__builtin_expect_with_probability(sizeof(int),4,0.9); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
