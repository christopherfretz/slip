struct X{ static const bool m=sizeof(int)==4; };
const bool X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
