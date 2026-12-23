struct X{ static const int m=__builtin_memcmp("abc","abd",sizeof(int)/2)==0?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
