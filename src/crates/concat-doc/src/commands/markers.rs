// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! Markers on a sequence's own time: a place a person named, to cut to
//! and line other things up with.
//!
//! A marker belongs to the sequence, not to a clip, so it stays where it
//! was put while the clips under it are moved, trimmed and replaced. A
//! clip's own markers (`Item::markers`) are on its content time and ride
//! the clip; they are another matter, and these commands do not touch
//! them.
//!
//! The list is kept in time order, earliest first, so the rail draws it
//! as it stands and the step to the next marker is the next one along. A
//! marker whose id this document does not hold is nothing, as everywhere
//! else a command names a row that is not there.

use crate::id::TypedId;
use crate::model::{Color, Entry, Marker, MarkerId, Residual, Sequence, SequenceId};
use crate::time::{Tick, TickDur};

use super::{CommandError, Ed};

impl Ed<'_> {
    /// The sequence holding a marker, if any does.
    fn sequence_of_marker(&self, marker: MarkerId) -> Option<SequenceId> {
        self.d.sequences.index().holding(marker.any()).next()
    }

    /// Changes one marker where it is held. Nothing when no sequence
    /// holds it.
    fn marker_mut(
        &mut self,
        marker: MarkerId,
        change: impl FnOnce(&mut Marker),
    ) -> Result<(), CommandError> {
        let Some(sequence) = self.sequence_of_marker(marker) else {
            return Ok(());
        };
        self.d.sequences.update(sequence, |s| {
            for entry in s.markers.iter_mut() {
                if let Some(held) = entry.known_mut()
                    && held.id == marker
                {
                    change(held);
                    break;
                }
            }
            sort_markers(s);
        })?;
        Ok(())
    }

    /// A marker on the sequence showing, at `at` and named `name`.
    /// Answers with it.
    pub(crate) fn add_marker(&mut self, at: Tick, name: &str) -> Result<MarkerId, CommandError> {
        let sequence = self.showing()?;
        let id: MarkerId = self.mint()?;
        let marker = Marker {
            id,
            at: at.max(Tick::ZERO),
            len: TickDur::ZERO,
            name: name.trim().to_owned(),
            color: None,
            residual: Residual::default(),
        };
        self.d.sequences.update(sequence, |s| {
            s.markers.push(Entry::Known(marker));
            sort_markers(s);
        })?;
        Ok(id)
    }

    /// A marker to another place on its sequence's time.
    pub(crate) fn move_marker(&mut self, marker: MarkerId, at: Tick) -> Result<(), CommandError> {
        let at = at.max(Tick::ZERO);
        self.marker_mut(marker, |held| held.at = at)
    }

    /// What a marker says. A blank name leaves it unnamed, which is a
    /// marker like any other: the rail draws its line without a label.
    pub(crate) fn rename_marker(
        &mut self,
        marker: MarkerId,
        name: &str,
    ) -> Result<(), CommandError> {
        let name = name.trim().to_owned();
        self.marker_mut(marker, |held| held.name = name)
    }

    /// A marker's colour, or `None` for the window's own.
    pub(crate) fn set_marker_color(
        &mut self,
        marker: MarkerId,
        color: Option<Color>,
    ) -> Result<(), CommandError> {
        self.marker_mut(marker, |held| held.color = color)
    }

    /// Markers, wherever they are held. Ids the document does not hold
    /// are nothing, so removing the same marker twice is not an error.
    pub(crate) fn remove_markers(&mut self, markers: &[MarkerId]) -> Result<(), CommandError> {
        let mut by_sequence: Vec<(SequenceId, Vec<MarkerId>)> = Vec::new();
        for marker in markers {
            let Some(sequence) = self.sequence_of_marker(*marker) else {
                continue;
            };
            match by_sequence.iter_mut().find(|(id, _)| *id == sequence) {
                Some((_, held)) => held.push(*marker),
                None => by_sequence.push((sequence, vec![*marker])),
            }
        }
        for (sequence, going) in by_sequence {
            self.d.sequences.update(sequence, |s| {
                s.markers.retain(|entry| match entry.known() {
                    Some(held) => !going.contains(&held.id),
                    // One this build could not read is left alone: it is
                    // not ours to throw away.
                    None => true,
                });
            })?;
        }
        Ok(())
    }
}

/// The markers of a sequence in time order, earliest first. The sort is
/// stable, so two at the same tick keep the order they were added in and
/// a marker does not jump over one already there.
///
/// An entry this build could not read has no time to sort by: the read
/// ones are ordered among themselves and poured back into the places
/// they held, and the unread stay where they are.
fn sort_markers(sequence: &mut Sequence) {
    let mut read: Vec<Marker> = sequence
        .markers
        .iter()
        .filter_map(|entry| entry.known().cloned())
        .collect();
    read.sort_by_key(|marker| marker.at);
    let mut reading = read.into_iter();
    for entry in sequence.markers.iter_mut() {
        if let Entry::Known(slot) = entry
            && let Some(marker) = reading.next()
        {
            *slot = marker;
        }
    }
}
