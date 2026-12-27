"""Block-scope nominee: candidate programs for the finding."""
from progs import P
R=('llvm::sys','llvm::msys')
P['b0']=(R,{'m.cpp':'namespace llvm {\nnamespace sys { }\nnamespace w {\nnamespace msys { }\nint g() { using namespace sys; return 7; }\n}\n}\nint main() { return llvm::w::g(); }\n'})
P['b1']=(R,{'m.cpp':'namespace llvm {\nnamespace sys { int f() { return 7; } }\nnamespace w {\nnamespace msys { }\nint g() { using namespace sys; return 7; }\n}\n}\nint main() { return llvm::w::g(); }\n'})
P['b2']=(R,{'m.cpp':'namespace llvm { namespace sys { int f(); } }\nusing namespace llvm;\nnamespace w {\nnamespace msys { }\nint g() { using namespace sys; return 7; }\n}\nint main() { return w::g(); }\n'})
P['b3']=(R,{'m.cpp':'namespace llvm { namespace sys { int f(); } }\nusing namespace llvm;\nnamespace w {\nnamespace msys { int h(); }\nint g() { using namespace sys; return 7; }\n}\nint main() { return w::g(); }\n'})
P['b4']=(R,{'m.cpp':'namespace llvm { namespace sys { int f(); } }\nusing namespace llvm;\nnamespace w {\nnamespace msys { }\nusing namespace sys;\n}\nint main() { return 7; }\n'})
P['c0']=(R,{'m.cpp':'namespace llvm {\nnamespace sys { int f(); }\nnamespace w {\nnamespace msys { }\nvoid g() { using namespace sys; }\n}\n}\nint main() { return 7; }\n'})
P['c1']=(R,{'m.cpp':'namespace llvm {\nnamespace sys { int f() { return 7; } }\nnamespace w {\nnamespace msys { int f() { return 50; } }\nvoid g() { using namespace sys; }\n}\n}\nint main() { return 7; }\n'})
P['c2']=(R,{'m.cpp':'namespace llvm {\nnamespace sys { int f() { return 7; } }\nnamespace w {\nnamespace msys { int f() { return 50; } }\nint g() { using namespace sys; return f(); }\n}\n}\nint main() { return llvm::w::g(); }\n'})
