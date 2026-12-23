template<class T> struct X{ static const int m=float(0.1)*sizeof(T)>0?3:4; };
int main(){ return 30+int(X<int>::m); }
