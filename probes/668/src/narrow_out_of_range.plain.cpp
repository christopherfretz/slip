struct X{ static const signed char m=(signed char)(259+0*sizeof(int)); };
const signed char X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
