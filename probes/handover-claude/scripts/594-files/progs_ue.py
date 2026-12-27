P={}
M='int main() { return legacy::f() - 3; }\n'
E='enum class E { a = 3 };'
for n,m in {
 'two':f'#define B namespace legacy {{ {E} }} namespace legacy {{ using enum E; int f() {{ return int(a); }} }}\nB\n',
 'one':f'#define B namespace legacy {{ {E} using enum E; int f() {{ return int(a); }} }}\nB\n',
 'second-macro':f'namespace legacy {{ {E} }}\n#define B namespace legacy {{ using enum E; int f() {{ return int(a); }} }}\nB\n',
 'decl':f'#define B namespace legacy {{ {E} }} namespace legacy {{ using E::a; int f() {{ return int(a); }} }}\nB\n',
 'decl-one':f'#define B namespace legacy {{ {E} using E::a; int f() {{ return int(a); }} }}\nB\n',
 'plain':f'namespace legacy {{ {E} }} namespace legacy {{ using enum E; int f() {{ return int(a); }} }}\n',
 'plain-stay':f'namespace legacy {{ {E} }} namespace legacy {{ using enum E; int f() {{ return int(a); }} }}\n',
}.items(): P[n]={'m.cpp':m+M}
P['plain-stay']['policy']='stay legacy::f\n'
