struct X{ static const int m=__builtin_fpclassify(1,2,3,4,5,double(sizeof(int))); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
