namespace b { int ax() { return 1; } } namespace c { int y() { return 0; } int by() { return 2; } } int u() { return b::ax() + c::y() + c::by(); }
