namespace legacy { template <class F> int q(F f) { return f(); } inline int g() { return q([] { return 7; }); } }
int main() { return legacy::g(); }
