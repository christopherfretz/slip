template<class T> struct X{ static const int m=(1u<<int(sizeof(T)*8))*0+3; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
