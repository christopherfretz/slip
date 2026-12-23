typedef int V4 __attribute__((vector_size(16)));
template<class T> struct X{ static const int m=__builtin_shufflevector(V4{1,2,3,4},V4{},2,1,0,3)[0]+0*sizeof(T); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
