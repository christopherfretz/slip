template<class T> struct X{ static const int m=1e-300*1e-300*sizeof(T)==0?3:4; };
int main(){ return 30+int(X<int>::m); }
