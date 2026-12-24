namespace legacy { struct Q { int a, b; }; auto [x, y] = Q{3, 4}; }
int main() { return legacy::x + legacy::y; }
