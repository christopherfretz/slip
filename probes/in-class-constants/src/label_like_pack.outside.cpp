template<int... I> struct Q{ static const int v=(I+...); };
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=Q<1,2>::v+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
