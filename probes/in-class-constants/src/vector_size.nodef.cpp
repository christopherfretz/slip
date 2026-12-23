typedef int V4 __attribute__((vector_size(16)));
template<class T> struct X{ static const int m=sizeof(V4)/4+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
