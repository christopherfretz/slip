# The trial

34 units (`units.txt`): the 30 that were asked, and four that declare names of the steps file. With the 30 alone the run
ended after its survey: a `rename` line whose name no unit declares is an error (`there is no clang::format_clang`).

- 33 of the 34 images do not parse, and all 33 fail first at one place, `Basic/SourceLocation.h:232`.
- The run keeps all 19 directives that name `clang` and that its readers show. The records of each of the 19 name a
  declaration of `clang` that stays (`directives.md`). None is kept only for an entity the plan does not know.
- *Reading:* the cause is the choice of units, as in the trial of the fifth pass. Few units define few members, and a
  class with a used member that no unit defines stays (rule S2). In this trial 626 entities stay for a rule of their own.
  So the trial says that the scripts and the tool work, and nothing about the directive cure.
