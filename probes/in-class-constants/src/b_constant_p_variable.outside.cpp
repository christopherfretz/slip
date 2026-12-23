int gn=3;
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=__builtin_constant_p(gn)?3:4+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
