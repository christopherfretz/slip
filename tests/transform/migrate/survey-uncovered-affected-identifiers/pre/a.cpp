namespace legacy {
struct Gizmo { int x; };
}
#if 0
int dead() { return legacy::Gizmo{1}.x; }
#endif
int live() { return legacy::Gizmo{2}.x; }
