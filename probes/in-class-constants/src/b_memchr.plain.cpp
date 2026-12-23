struct X{ static const int m=__builtin_memchr("abc",98,3)!=0?3+0*sizeof(int):4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
