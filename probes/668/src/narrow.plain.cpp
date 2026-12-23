struct X{ static const signed char m=300+0*sizeof(int)-297; };
const signed char X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
