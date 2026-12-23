extern int w __attribute__((weak)); 
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=&w==nullptr?3+0*sizeof(T):4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
