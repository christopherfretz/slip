namespace legacy { struct Q { friend constexpr int operator|(Q, Q) { return 0; } }; } namespace acme { struct K { int v; }; }
int main() { return (legacy::Q{} | legacy::Q{}) + acme::K{}.v; }
