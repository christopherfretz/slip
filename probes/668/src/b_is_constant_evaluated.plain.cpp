struct X{ static const int m=__builtin_is_constant_evaluated()?int(sizeof(int))-1:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
