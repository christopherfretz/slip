constexpr char os[3]={};
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=__builtin_dynamic_object_size(os,0)+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
