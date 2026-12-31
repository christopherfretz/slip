namespace legacy { template <auto F> struct Q { static int q() { return F(); } }; inline int g() { return Q<[] { return 7; }>::q(); } }
int main() { return legacy::g(); }
