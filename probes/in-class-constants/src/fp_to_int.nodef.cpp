template<class T> struct X{ static const int m=int(3.9)+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
