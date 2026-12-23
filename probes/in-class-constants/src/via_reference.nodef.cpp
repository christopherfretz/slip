constexpr double g=1e300;
constexpr const double& r=g;
template<class T> struct X{ static const int m=r*sizeof(T)*1e10>1?3:4; };
int main(){ return 30+int(X<int>::m); }
