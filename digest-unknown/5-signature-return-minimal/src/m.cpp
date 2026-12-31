namespace legacy { inline decltype([] { return 7; }) g() { return {}; } }
int main() { return legacy::g()(); }
