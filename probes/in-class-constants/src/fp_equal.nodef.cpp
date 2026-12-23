template<class T> struct X{ static const int m=0.1*sizeof(T)==0.4?3:4; };
int main(){ return 30+int(X<int>::m); }
