typedef int V4 __attribute__((vector_size(16)));
template<class T> struct X{ static const int m=V4{1,2,3,4}[2]+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
