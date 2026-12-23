template<class T> struct X{ static const int m=reinterpret_cast<int*>(sizeof(T))!=nullptr?3:4; };
int main(){ return 30+int(X<int>::m); }
