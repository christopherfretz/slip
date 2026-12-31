namespace legacy { template <auto F> int q = F(); inline int g() { return q<[] { return 7; }>; } }
int main() { return legacy::g(); }
