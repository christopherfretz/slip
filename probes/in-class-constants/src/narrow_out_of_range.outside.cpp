template<class T> struct X{ static const signed char m; };
template<class T> const signed char X<T>::m=(signed char)(259+0*sizeof(T));
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
