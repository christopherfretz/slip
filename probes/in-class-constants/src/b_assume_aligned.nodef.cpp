constexpr int ga[4]={1,2,3,4};
template<class T> struct X{ static const int m=*(const int*)__builtin_assume_aligned(&ga[2],4)+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
