struct X{ static const int m=__builtin_bit_cast(int,1.0f)>int(sizeof(int))?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
