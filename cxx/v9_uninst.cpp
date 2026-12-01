namespace ext { struct E {}; namespace ops { constexpr int operator|(E, E) { return 0; } } }
namespace legacy { using ::ext::ops::operator|; template <class T> int never(T a) { return a | a; } struct K { int v; }; }
int main() { return legacy::K{}.v; }
