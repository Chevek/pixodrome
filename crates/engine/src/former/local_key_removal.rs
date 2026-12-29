//! How the former plan brought the protected games back, without the local key.

use super::EAC_ENTRY;
use super::verdict::is_leaving;
use crate::local_key_first::LOCAL_KEY_REQUEST;
use crate::local_key_removal::LOCAL_KEY_REMOVAL;
use crate::resolution::{Resolution, Selection};
use crate::{Answer, Detection, ExpectedRestart, LocalKey, Warning};

impl<'a> Resolution<'a, '_> {
    /// How to play the protected games again, with the local key enrolled. Nothing if this
    /// selection already goes there, or if the EAC entry would not come afterwards.
    pub(crate) fn protected_games_on_request(&self, selection: &Selection<'a>) -> Option<Warning> {
        let is_enrolled = matches!(
            self.analysis.local_key(),
            LocalKey::Enrolled | LocalKey::Replaced
        );
        if !is_enrolled
            || !self.are_detected(&[Detection::SecureBoot])
            || selection.contains(LOCAL_KEY_REMOVAL)
        {
            return None;
        }
        let to_play = self.to_play_protected_games(selection)?;
        to_play.first?;
        let add = to_play.whole_answer();
        // The user may have asked for what needs this key.
        let with = self.with_additions(&add)?;
        let is_possible =
            with.contains(LOCAL_KEY_REMOVAL) && add.iter().all(|id| with.contains(id));
        is_possible.then_some(Warning::ProtectedGamesOnRequest { add })
    }

    /// An unknown key that is not the local one, which Pixodrome never removes: the EAC entry stays
    /// out, whatever becomes of the local key.
    pub(crate) fn other_unknown_key(&self, selection: &Selection<'a>) -> Option<Warning> {
        if self.analysis.other_unknown_key() != Answer::Yes
            || self.analysis.local_key() == LocalKey::Undetermined
        {
            return None;
        }
        let goes = is_leaving(self.catalogue, self.analysis, |m| selection.contains(&m.id));
        // The local key that the next start brings keeps the entry out too.
        let is_awaited = |expected: &ExpectedRestart| {
            let mut asked = expected.modifications.iter();
            asked.any(|id| id == LOCAL_KEY_REQUEST)
        };
        let expected = self.analysis.expected_restart.as_ref();
        let is_only_obstacle = || {
            !expected.is_some_and(is_awaited)
                && self.are_detected(&[Detection::SecureBoot])
                && self.has_eac_entry_without_unknown_key(&[])
        };
        (goes || is_only_obstacle()).then(|| Warning::OtherUnknownKey {
            id: EAC_ENTRY.into(),
        })
    }
}
