struct X{ static const int m=__builtin_abs(-2147483647-int(sizeof(int)/4))<0?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
