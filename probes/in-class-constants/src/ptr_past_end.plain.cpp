constexpr int g1=1,g2=2; constexpr int ga[4]={1,2,3,4};
struct X{ static const int m=&ga[sizeof(int)+1]==&ga[0]?4:3; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
