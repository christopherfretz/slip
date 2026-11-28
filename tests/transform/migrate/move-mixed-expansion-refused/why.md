09 §5.3 `mixed_expansion`: a single macro invocation that declares both a stayer
and a mover cannot be split by a tier-0 wrap.
Pre-image: `DEFINE_BOTH(stayer, mover)` declares `legacy::stayer()` (pinned by
S3) and `legacy::mover()` in one expansion.
Expected refusal: `refuse(mixed_expansion)` at `a.cpp:3:1` pinning the mover
declared by the expansion (`legacy::mover()`).
