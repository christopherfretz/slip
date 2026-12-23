struct X{ static const int m=sizeof(int)==4?3:(__builtin_trap(),4); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
