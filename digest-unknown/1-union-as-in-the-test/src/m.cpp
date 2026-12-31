namespace acme { static union { int i; long l; }; } int read(){return acme::i;}
namespace legacy { int g(){return 0;} }
int main() { acme::i = 4; return read(); }
