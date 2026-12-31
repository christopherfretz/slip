namespace legacy { template <auto F> int q() { return F(); } inline int g() { return q<[] { return 7; }>(); } }
int main() { return legacy::g(); }
