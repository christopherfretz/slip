template<class T> struct X{ static const int m=1e-300*1e-300*sizeof(T)==0?3:4; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
