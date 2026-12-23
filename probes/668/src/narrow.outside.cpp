template<class T> struct X{ static const signed char m; };
template<class T> const signed char X<T>::m=300+0*sizeof(T)-297;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
