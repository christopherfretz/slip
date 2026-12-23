constexpr double g=1e300;
constexpr const double& r=g;
struct X{ static const int m=r*sizeof(int)*1e10>1?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
