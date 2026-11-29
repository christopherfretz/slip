namespace acme { int x() { return 0; } }
namespace acme { int h() { struct L { struct In; }; struct L::In { int v; }; L::In i{1}; return i.v; } }
