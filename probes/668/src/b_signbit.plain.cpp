struct X{ static const int m=__builtin_signbit(-1.0*sizeof(int))?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
