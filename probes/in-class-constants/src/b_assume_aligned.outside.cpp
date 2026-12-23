constexpr int ga[4]={1,2,3,4};
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=*(const int*)__builtin_assume_aligned(&ga[2],4)+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
