constexpr char os[3]={};
struct X{ static const int m=__builtin_dynamic_object_size(os,0)+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
