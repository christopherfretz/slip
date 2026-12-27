L='namespace legacy { extern "C" inline int cf(int x) { return x; } }\n'
C='namespace legacy { class A { friend int cf(int); int v = 7; }; }\n'
M='int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }\n'
F='extern "C" int cf(int);\n'; T='namespace third { extern "C" int cf(int); }\n'
D='namespace legacy { extern "C" int cf(int); }\n'
R='namespace legacy { extern "C" int cf(int) { return A{}.v; } }\n'
S='namespace legacy { struct Other { int v = 7; }; }\nint other() { return legacy::Other{}.v; }\n'
P={'file-first':(F+L,C+S+M,7,7),'third-first':(T+L,C+S+M,7,7),'legacy-first':(L+F,C+S+M,7,7),
 'file-reads':(F+D,C+R+S+M,7,7),'third-reads':(T+D,C+R+S+M,7,7)}
