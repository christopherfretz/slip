enum class K{ k0,k1,k2,k3 };
struct X{ static const K m=sizeof(int)==4?K::k3:K::k2; };
const K X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
