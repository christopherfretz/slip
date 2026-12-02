# Fable design revisit 232r: WP-232 (verify-U) after two rounds of wrong answers (model: fable; designer; 2026-12-02)

Your answer is taken as the design. Write it to `/Volumes/AgentWork/slip-helper/.build/design-232r/design.md` and put clang 19 proofs under `.build/design-232r/cxx/`.

## Why you are called
The operator's revisit triggers fired:
- **(a)** wrong answers (WA) in two consecutive review rounds;
- **(b)** a WA in a class an earlier round claimed closed;
- **(c)** WA-A sits in Slip code that decides what lookup would find.

The operator's standing rules apply in full:
- **Kiln is mutable, so there is no fix-up infrastructure.** A missing or wrong Kiln record is fixed at Kiln by a request, never patched, re-derived or emulated in Slip.
- **There is no second reader.** Nothing outside Kiln decides token boundaries, comments, literals or directives.
- **Findings become tests.** Every finding's repro lands as a permanent non-`zz` test.
- **Correctness first:** a refusal (fail closed) is always acceptable, and a silent wrong image never is.
- **Viability means the operator's namespace migration** on real code (LLVM).

## The unit
WP-232 (verify-U) is PR #82, neon's branch `origin/wp/232-verify-u`, head `423098296` (holds main `c41890c79`).
- The package text is `docs/wp/WP-232.md` on that branch.
- Review 1 is FIX: `/Volumes/AgentWork/slip-helper/.build/review-232/findings.md`, probes on `origin/review-probes/232`.
- FR1 is neon's round. It deleted the R1/R2 lookup heuristics and the U1 pairing, kept only the U4 friend keep on Kiln `FriendForm` rows, and added `content_key_split` (Reason 30, fail-closed). Its handback is `.build/review-232/neon-handback-fr1.md`.
- **Re-check b is FIX:** `.build/review-232/b/findings.md`. Its probes are on `origin/review-probes/232b` (`5010b91bb`: `crates/slip_refactor/tests/zz_review-232b_cases.rs`, 20 cases). It found:
  - **WA-A:** the U4 keep fires on `FriendForm` rows with `qualifier: None`. Kiln writes such rows for constexpr/consteval/inline friends and for template-id friends (`friend int g<>(C);`). Lookup for the template-id friends is ordinary ([temp.friend]/1.3), so a dependency's `acme::inner::g` captures them. clang 19 proves the wrong image (pre exits 1, post exits 3).
  - **WA-B:** Pass 5b keeps the empty-mover root whole. A block holding only `using namespace ::ext;` that collides with a staying copy stays in `legacy` with no refusal, which silently drops the moving copy's effect (pre 1, post 2; variant ill-formed).
  - **MF:** the KM2 tests are only ignored, not pinned live.
  - **N:** over-refusal pins the whole root; the plain WP-228 N-3 directive-in-Mixed shape is unpinned; `friend_spec_split` reports a false `derived_changed`.
  - Q7 lists the textual and semantic overlap with P-b (unit ids for TU-local content units).

## Read
- `slip/docs/design/09-namespace-migration.md` (from `origin/main`), and its friend capture test if there is one.
- `docs/design/05-kiln-interface.md`.
- `spec/migrate.md` and `spec/verify.md` on the PR branch.
- `docs/requests/kiln-workarounds.md` (the ledger).
- **P-b** (unit-id function `slip_digest::query::unit_id_of`, branch `origin/wp/224-pb` head `6e0e90c04`, about to merge first). Read `spec/model.md` §3.1 there.
- **Kiln:** read from a Kiln worktree at **Kiln `origin/main` `7725bc40e`**, made under `/Volumes/AgentWork/slip-helper/slip/.worktrees/` and removed at the end. Do not move any existing checkout's pin. That main holds:
  - 3961 (one Ordinary route per using-directive path, `UdirPath`, `WrittenRefs::route_udirs`);
  - 3959 (`route_state`);
  - 3965;
  - the `FriendForm` records (`kiln_sema/src/class/friend.rs`).
  - **Kiln WP-3848** (queried lookup on a post-image program P′, PR #1020, not landed) has a signed contract: "P′ well-formed & Ok ⇒ answer = plain lookup on P′; ill-formed ⇒ any answer". Queried lookups report Ambiguous/NotFound as answers. Well-formed means the Kiln front end accepts P′. Ask kiln-helper (via me, in your output) whatever you need to know about whether 3848 covers friend-declaration lookup.

## Questions
1. **Fix, narrow, or split?** The reviewer's minimal fix is:
   - respell all `Specialization` (template-id) friend rows, losing 3 newly verified friend images;
   - make the empty-root case refuse.

   Is that the right next round? Or does verify-U need a different structure, for example deciding friend keep/respell from a Kiln query on P′, or making content-keyed units owned by (file, unit id) through P-b's one function? Weigh correctness, then how soon the migration runs on LLVM, then quota.
2. **Friend declarations.** Give the rule for when a moved or staying friend declaration keeps its written spelling and when it is requalified, decided from Kiln records only:
   - `FriendForm`;
   - routes;
   - 3848's query when it lands;
   - an interim fail-closed rule until then.

   Cover these shapes: plain, constexpr/inline, template-id, function-template, class-template enclosing, macro-written, qualified, and the class stays while the target moves.
3. **Content-keyed units** (static_assert, file-scope asm, using-directives, consteval blocks, anonymous unions, unnamed-namespace contents). Give their identity, ownership and collision rule, so that every outcome is either the effect-preserving image or a refusal. Cover:
   - WA-B and its variant;
   - over-refusal (refuse the minimum, not the whole root);
   - TU-local ids from P-b's `unit_id_of`.

   Say whether the WP-228 N-3 directive shape (a directive in a Mixed block ahead of a stayer that uses it) can be decided from 3961's `route_udirs` rather than left pinned-rejected.
4. **Bug classes and variants.** Show how each finding (WA-A, WA-B, MF, the N items) closes under your design. Use clang 19 pre/post proofs on the reviewer's probes and your own variants. Name the bug class for each, so the implementer and reviewer can run their own variants.
5. **Packages.** Who does what and in what order:
   - neon implements, and the rule-b fix rounds from round 2 are Opus;
   - give tests, mutants and stop conditions;
   - give the merge order with P-b (merging first) and the WP-237 pin move to Kiln `7725bc40e` (neon, right after WP-233);
   - set a cap before the next revisit.
6. **Spec text and ledger rows**, as replacement text.

## Output
`design.md` with:
- §0, the verdict and the decision of Q1;
- one section per question;
- a "What goes to kiln-helper now" list, with each item a self-contained request including its repro (kiln-helper cannot read Slip's repository).

Keep it under about 400 lines. clang 19 is on the host (`clang++-19`). Source `/Volumes/AgentWork/slip-helper/scripts/env.sh` in the same command as any cargo command. Builds go only under `/build/slip-helper`. Write only under `.build/design-232r/` and your worktree, and remove the worktree (and its `/build/slip-helper/target-<name>`) at the end. Do not modify any branch.

## Kiln's answers (kiln-helper, 2026-12-02 00:41)
1. **3848 does NOT cover friend declarators.** Its contract is qualified `N::name` over a view, checked against plain qualified lookup on P′. A friend declarator binds through one of two different lookups:
   - (a) a template-id friend uses ordinary unqualified lookup from the class scope ([temp.friend]/1.3);
   - (b) a plain unqualified friend uses the innermost-enclosing-namespace redeclaration check ([dcl.meaning]). That check includes inline-namespace members, ignores using-directives and outer scopes, and for a local class looks at the innermost non-class scope ([class.friend]/11).

   kiln-helper will treat friend declarators as a second consumer. The plan is a follow-up row on the same machinery (deny-by-default stable(), the differential harness at both extremes), with the same contract shape. It asks "what would this friend declarator bind to on P′" and answers with {rule, entity} | NotFound (meaning it introduces a new declaration) | Ambiguous | Refused. Work starts after #1020 lands (round 13, one narrow fix left). 232r may send the precise request to shape that row.
2. **The per-friend record on main is implicit but derivable.** A `FriendForm` row (`crates/kiln_ast/src/friend_form.rs`, spec/ast.md §23) exists only when the friend is written with parts the target can't hold:
   - `qualifier: Some(_)` → qualified lookup. `kind` is Function, Constructor, Destructor, Conversion or Class.
   - `kind == Specialization` with `qualifier: None` → ordinary lookup for a template-id. `found` is the function templates that lookup found (first declarations), and `entity` is what the name refers to (with flag DEPENDENT it is a candidate).
   - No row → a plain unqualified friend (innermost-namespace rule). The bound declaration is `Decls::friend_target(d)`.

   There is no explicit binding-rule enum and no record of what the innermost-namespace check found when it introduced a new declaration. Kiln offers a small row on request: `friend_binding(d) -> {Rule, Option<DeclId>}`.
