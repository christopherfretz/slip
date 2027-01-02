//! WP-1123 (`spec/migrate.md` §4.3, `spec/landed/migrate/WP-1123.md`). One call of a
//! read-only macro writes its file-local declarations into an owned opening. They are one
//! text, so they are on one side, and the units that name them say on which: a user that
//! stays and names them in text that no edit reaches is the root of their stay. The tie has
//! that direction only, since a user that moves is no reason for another to stay.
use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::macro_locals::MacroLocal;

/// The arm of a declaration that stays for a user of it.
pub(super) const LOCAL: &str = "macro_local";
/// The arm of a user that is kept since the declarations that it names stay.
pub(super) const USER: &str = "macro_local_user";

/// What one call writes that stays for one user, though another is to move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitMacroLocals {
    /// The file and the first byte of the call.
    pub at: (Vec<u8>, u64),
    pub locals: BTreeSet<Digest>,
    /// The users that stay by themselves.
    pub staying: BTreeSet<Digest>,
    /// Those that were to move. They stay in this plan, and it is not to be published.
    pub kept: BTreeSet<Digest>,
}

#[derive(Default)]
struct Call {
    locals: BTreeSet<Digest>,
    /// True if a name of it is in text that no edit reaches.
    users: BTreeMap<Digest, bool>,
    /// The locals stay for a user.
    follows: bool,
    /// One of them stays for a reason of its own, and this rule says nothing.
    own: bool,
    staying: BTreeSet<Digest>,
    kept: BTreeSet<Digest>,
}

/// The calls of every observer.
#[derive(Default)]
pub(super) struct MacroLocals(BTreeMap<(Vec<u8>, u64), Call>);

/// A unit that stays now, and the one that it stays for.
pub(super) type Follower = (Digest, Digest);

impl MacroLocals {
    pub fn read(&mut self, file: &[u8], rows: Vec<MacroLocal>) {
        for row in rows {
            let call = self.0.entry((file.to_vec(), row.call)).or_default();
            call.locals.insert(row.unit);
            for (user, fixed) in row.users {
                *call.users.entry(user).or_default() |= fixed;
            }
        }
    }

    /// The declarations name each other in the one text that they are.
    pub fn join(&mut self) {
        for call in self.0.values_mut() {
            call.users.retain(|user, _| !call.locals.contains(user));
        }
    }

    /// The declarations of each call that has to stay now: a user stays whose text cannot
    /// name them elsewhere. One with the names in owned text alone is no reason, also where
    /// no other user is: the path is written where that text takes one. Where it takes none,
    /// the image parses only if the name is still found from the new namespace without a path.
    pub fn follow(&mut self, stays: &dyn Fn(&Digest) -> bool) -> Vec<Follower> {
        let mut out = Vec::new();
        for call in self.0.values_mut().filter(|call| !call.follows && !call.own) {
            if call.locals.iter().any(stays) {
                call.own = true;
                continue;
            }
            let fixed = call.users.iter().find(|(user, fixed)| **fixed && stays(user));
            let Some((&user, _)) = fixed else { continue };
            call.follows = true;
            out.extend(call.locals.iter().map(|&local| (local, user)));
        }
        out
    }

    /// The users that would move away from declarations which stay, asked once nothing
    /// else is added. An image in which they move does not parse: no path is planned to a
    /// name that only its file knows, and text that no edit reaches can have none.
    pub fn keep(&mut self, stays: &dyn Fn(&Digest) -> bool) -> Vec<Follower> {
        let mut out = Vec::new();
        for call in self.0.values_mut().filter(|call| call.follows) {
            let (staying, moving): (BTreeSet<_>, BTreeSet<_>) =
                call.users.keys().partition(|user| stays(user));
            let Some(&local) = call.locals.first().filter(|_| !moving.is_empty()) else { continue };
            call.staying.extend(staying.difference(&call.kept));
            out.extend(moving.iter().map(|&user| (user, local)));
            call.kept.extend(moving);
        }
        out
    }

    /// What stays for what in the end, each with the arm of the tie: the declarations for
    /// every user that holds them, and those that are kept for the declarations.
    pub fn ties(&self, stays: &dyn Fn(&Digest) -> bool) -> Vec<(Digest, Digest, &'static str)> {
        let mut out = Vec::new();
        for call in self.0.values().filter(|call| call.follows) {
            for (&user, &fixed) in call.users.iter().filter(|(user, _)| stays(user)) {
                let kept = call.kept.contains(&user);
                if !kept && !fixed {
                    continue;
                }
                let pairs = call
                    .locals
                    .iter()
                    .map(|&local| if kept { (local, user, USER) } else { (user, local, LOCAL) });
                out.extend(pairs);
            }
        }
        out
    }

    /// The calls with users on both sides.
    pub fn split(self) -> Vec<SplitMacroLocals> {
        let split = self.0.into_iter().filter(|(_, call)| !call.kept.is_empty());
        let split = split.map(|(at, Call { locals, staying, kept, .. })| SplitMacroLocals {
            at,
            locals,
            staying,
            kept,
        });
        split.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Digest = Digest([1; 32]);
    const B: Digest = Digest([2; 32]);
    const F: Digest = Digest([8; 32]);
    const E: Digest = Digest([9; 32]);

    fn calls(users: &[(Digest, bool)]) -> MacroLocals {
        let mut calls = MacroLocals::default();
        // Two observers, of which one sees no user.
        for users in [users, &[]] {
            let row = |unit| MacroLocal { call: 3, unit, users: users.iter().copied().collect() };
            calls.read(b"/a.cpp", vec![row(F), row(E)]);
        }
        calls.join();
        calls
    }

    #[test]
    fn all_declarations_of_a_call_stay_for_a_user_that_stays() {
        assert_eq!(calls(&[(A, true)]).follow(&|_| false), []);
        // One of the declarations names the other, which is no user that could stay.
        let mut one = calls(&[(A, true), (F, true)]);
        assert_eq!(one.follow(&|key| *key == A), [(F, A), (E, A)]);
        assert_eq!(one.follow(&|key| *key == A), []);
        assert_eq!(one.keep(&|key| *key == A), []);
        assert_eq!(one.split(), []);
    }

    #[test]
    fn a_name_that_an_edit_reaches_holds_nothing() {
        assert_eq!(calls(&[(A, false)]).follow(&|key| *key == A), []);
        let users = [(A, false), (B, true)];
        assert_eq!(calls(&users).follow(&|key| *key == A), []);
        let mut both = calls(&users);
        assert_eq!(both.follow(&|key| [A, B].contains(key)), [(F, B), (E, B)]);
        // They stay for the one that needs it, and nobody is kept.
        assert_eq!(both.keep(&|_| true), []);
        assert_eq!(both.ties(&|_| true), [(B, F, LOCAL), (B, E, LOCAL)]);
        let mut other = calls(&users);
        assert_eq!(other.follow(&|key| *key == B), [(F, B), (E, B)]);
        assert_eq!(other.keep(&|key| *key == B), [(A, F)]);
    }

    #[test]
    fn a_user_that_was_to_move_is_kept_and_told() {
        let mut both = calls(&[(A, true), (B, true)]);
        assert_eq!(both.follow(&|key| *key == A).len(), 2);
        assert_eq!(both.keep(&|key| *key == A), [(B, F)]);
        assert_eq!(both.keep(&|_| true), []);
        let ties = [(A, F, LOCAL), (A, E, LOCAL), (F, B, USER), (E, B, USER)];
        assert_eq!(both.ties(&|_| true), ties);
        let [split] = &both.split()[..] else { panic!("one call") };
        assert_eq!((&split.staying, &split.kept), (&[A].into(), &[B].into()));
        assert_eq!((&split.at, &split.locals), (&(b"/a.cpp".to_vec(), 3), &[F, E].into()));
    }

    #[test]
    fn a_kept_user_with_owned_text_follows_the_declarations() {
        let mut both = calls(&[(A, true), (B, false)]);
        assert_eq!(both.follow(&|key| *key == A).len(), 2);
        assert_eq!(both.keep(&|key| *key == A), [(B, F)]);
        let ties = [(A, F, LOCAL), (A, E, LOCAL), (F, B, USER), (E, B, USER)];
        assert_eq!(both.ties(&|_| true), ties);
    }

    #[test]
    fn a_declaration_that_stays_by_itself_is_left_as_it_is() {
        let mut own = calls(&[(A, true)]);
        assert_eq!(own.follow(&|key| *key == F), []);
        assert_eq!(own.follow(&|key| [A, F].contains(key)), []);
        assert_eq!(own.keep(&|key| *key == F), []);
    }
}
