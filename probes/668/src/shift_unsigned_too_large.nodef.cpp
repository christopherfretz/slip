template<class T> struct X{ static const int m=(1u<<int(sizeof(T)*8))*0+3; };
int main(){ return 30+int(X<int>::m); }
