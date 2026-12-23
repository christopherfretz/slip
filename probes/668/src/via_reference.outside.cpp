constexpr double g=1e300;
constexpr const double& r=g;
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=r*sizeof(T)*1e10>1?3:4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
