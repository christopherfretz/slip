constexpr int f(int n){ return 5+(n<<1); }
struct X{ static const int m=f(-int(sizeof(int)/4)); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
