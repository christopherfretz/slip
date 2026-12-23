struct X{ static const unsigned long m=sizeof(int)*2-1; };
const unsigned long X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
