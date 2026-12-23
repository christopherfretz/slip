typedef int V4 __attribute__((vector_size(16)));
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=sizeof(V4)/4+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
