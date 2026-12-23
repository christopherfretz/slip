template<class T> struct X{ static const unsigned long m; };
template<class T> const unsigned long X<T>::m=sizeof(T)*2-1;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
