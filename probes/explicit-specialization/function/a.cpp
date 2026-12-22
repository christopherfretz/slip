namespace legacy { template <class T> int tf() { return 1; } }
template <> int legacy::tf<int>() { return 2; }
int main() { return legacy::tf<int>(); }
