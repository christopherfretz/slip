struct X{ static const int m=int(__builtin_lround(0.7*sizeof(int))); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
