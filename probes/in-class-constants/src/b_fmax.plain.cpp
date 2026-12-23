struct X{ static const int m=int(__builtin_fmax(3.0,sizeof(int)/4.0)); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
