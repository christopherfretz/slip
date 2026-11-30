namespace acme { int z() { return 1; } int g() { return z(); } }
namespace modern { int z() { return 2; } int y() { return z(); } }
