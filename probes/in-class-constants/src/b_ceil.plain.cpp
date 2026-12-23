struct X{ static const int m=int(__builtin_ceil(0.6*sizeof(int))); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
