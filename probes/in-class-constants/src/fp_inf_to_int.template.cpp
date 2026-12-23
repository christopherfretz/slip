template<class T> struct X{ static const int m=int(__builtin_inf())+0*sizeof(T)==5?4:3; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
