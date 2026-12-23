struct X{ static const int m=int(__builtin_copysign(3.0,sizeof(int))); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
