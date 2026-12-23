struct X{ static const int m=float(0.1)*sizeof(int)>0?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
