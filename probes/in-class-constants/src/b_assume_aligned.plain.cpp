constexpr int ga[4]={1,2,3,4};
struct X{ static const int m=*(const int*)__builtin_assume_aligned(&ga[2],4)+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
