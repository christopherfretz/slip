constexpr char os[3]={};
template<class T> struct X{ static const int m=__builtin_dynamic_object_size(os,0)+0*sizeof(T); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
