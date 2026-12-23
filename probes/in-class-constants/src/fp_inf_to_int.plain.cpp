struct X{ static const int m=int(__builtin_inf())+0*sizeof(int)==5?4:3; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
