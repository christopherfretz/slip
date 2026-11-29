struct D { int v = ({ 2; }); };
int f() { return D().v; }
