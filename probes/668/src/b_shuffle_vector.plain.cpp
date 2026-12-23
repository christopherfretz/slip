typedef int V4 __attribute__((vector_size(16)));
struct X{ static const int m=__builtin_shufflevector(V4{1,2,3,4},V4{},2,1,0,3)[0]+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
