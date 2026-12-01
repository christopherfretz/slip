namespace legacy { struct Q { friend constexpr int operator|(Q, Q) { return 0; } }; struct K { int v; }; }
int main() { return (legacy::Q{} | legacy::Q{}) + legacy::K{}.v; }
