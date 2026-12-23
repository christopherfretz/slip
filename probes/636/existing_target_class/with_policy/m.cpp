namespace acme { struct Q { int n = 0; }; }
namespace legacy { struct M; struct N; struct Q { int n = 5; }; }
int main() { return legacy::Q{}.n; }
