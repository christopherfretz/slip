struct O{ int a,b; };
struct X{ static const int m=__builtin_offsetof(O,b)+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
