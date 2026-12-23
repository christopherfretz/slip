struct O{ int a,b; };
template<class T> struct X{ static const int m=(__UINTPTR_TYPE__)&((O*)0)->b+0*sizeof(T); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
