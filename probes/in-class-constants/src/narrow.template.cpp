template<class T> struct X{ static const signed char m=300+0*sizeof(T)-297; };
template<class T> const signed char X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
