namespace b { int x() { return 0; } int ax() { return 1; } } namespace c { int by() { return 2; } } int u() { return b::x() + b::ax() + c::by(); }
