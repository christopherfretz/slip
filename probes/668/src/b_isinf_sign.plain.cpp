struct X{ static const int m=__builtin_isinf_sign(double(sizeof(int)))?4:3; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
