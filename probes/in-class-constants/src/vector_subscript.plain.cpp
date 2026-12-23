typedef int V4 __attribute__((vector_size(16)));
struct X{ static const int m=V4{1,2,3,4}[2]+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
