# WP-802, the move of the Kiln pin: where the work stands

Start from `wip/802-trial` ea6016e2bc4dc937f141ed62a2400ef38f0b7440. It contains the two others:

- `work/802-pin-trial` 4931d8fe39e4c8d013bd99915c942928dd4893aa, the head of the draft pull request #507;
- `wip/802-state` b9d4e11a9ba478eb4ded9dfddba26a44f1a66fb1, the port alone.

Over 4931d8fe39 it adds the formatting fix, one paragraph of documentation and one turned row of `pitfalls`; no product code. Main has
moved since (#493, #500, #505), and these are not merged.

**Done:** the product port, digest scheme 21, the tables, the mutants. The `lib/Support` slice (C++17, level 19) at c78b0fee98 is equal to
the reference, in the engine and in the ladders: 3088 of 3090, wrong 0. Details are in `docs/wp/WP-802.md` on that branch.

**Hosted run:** 4931d8fe39 ended with 31 red tests and a red `cargo fmt`. 30 are red on purpose, see `red-expected.md`; the other is the row of
`pitfalls`. ea6016e2bc has had no hosted run.

**The pin in the branch is a trial:** Kiln 24cefac44a66ab0325b105209f84c2003d7629ea, on Kiln's temporary branch
`trial/pin-a939225f-c38aac63`, which may be deleted.

## Next, with the real pin

The real pin is Kiln's main c8b9d3935437eccf94899b4756f5482271922a0c. Nothing has been built against it. No commit message and no Markdown file
at that commit names WP-6640 (a search, not a test), so expect the tests that wait for it to stay red until a run says otherwise.

1. Set the submodule to it and follow "Steps for the next pin move" at the end of `docs/wp/WP-802.md`.
2. Rerun the touched test binaries, the partial moves (7 of 7 and 19 of 19), the slice, the closure and the plan of the 409-command
   database. All figures so far are from the trial pin.
3. The places of WP-6640 are pinned as "regression, to be cured". The right twins that stay red become `known_loss_…` tests.
4. Fill `PIN_SHA` and `PIN_COUNT` in `docs/wp/WP-802.md` (two places).
5. In the text of the pull request, replace what describes the trial, and measure the figures again. It has no placeholders. The lists of turned
   tests are an upper bound: the trial pin holds the first state of Kiln WP-6524 only.

## Files

- `red-expected.md`: the 30 tests and what each waits for.
- `pr-text-draft.md`: the draft of the next text of the pull request. It still describes the trial pin.
