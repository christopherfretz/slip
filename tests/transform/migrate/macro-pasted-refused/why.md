09 §9.1 (tier 3 / `PasteOperand`), §6.2 R4, R8, §11.2, §11.3: a name token
formed by token pasting (`##`) that needs an edit (R4 would qualify staying
`legacy::dep_val` inside moving `g()`) is refused `pasted` at the outermost
macro invocation with the ordinary-lookup pin set `{ctx(p)}`.
Pre-image: read-only `legacy::dep_val == 7`; `#define PASTE(A, B) A##B`; moving
`legacy::g()` expanding `PASTE(dep, _val)`.
Expected refusal: `refuse(pasted)` at `a.cpp:4:28` pinning `legacy::g()`.
Wrong edit: moving `g()` to `acme` without qualifying breaks `PASTE(dep, _val)`.
