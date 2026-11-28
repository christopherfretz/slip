09 §5.1 M1, §5.3 `macro_body`, §9.3: when a namespace block's header and braces
come from a read-only macro (`DEP_BEGIN_NS` / `DEP_END_NS` in `dep/ns.h`), the
definition-level edit of §9.2 does not apply and the block cannot be renamed.
Pre-image: `dep/ns.h` defines `DEP_BEGIN_NS` / `DEP_END_NS`; `a.cpp` defines
`mover()` inside that block.
Expected refusal: `refuse(macro_body)` at `a.cpp:2:1` pinning `legacy::mover()`.
Editing the read-only macro is forbidden; leaving the block unrenamed while
respelling uses would leave `mover` in `legacy`.
