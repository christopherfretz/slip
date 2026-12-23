template<class T> struct X{ static const int m=int(__imag__(3i))+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
