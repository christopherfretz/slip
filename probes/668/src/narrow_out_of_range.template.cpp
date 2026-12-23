template<class T> struct X{ static const signed char m=(signed char)(259+0*sizeof(T)); };
template<class T> const signed char X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
