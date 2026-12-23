constexpr int g1=1,g2=2; constexpr int ga[4]={1,2,3,4};
template<class T> struct X{ static const int m=&ga[0]<&ga[sizeof(T)/4]?3:4; };
int main(){ return 30+int(X<int>::m); }
