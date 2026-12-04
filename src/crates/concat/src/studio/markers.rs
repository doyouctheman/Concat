// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! The timeline's own markers in the editor: a place a person named, to
//! cut to and line other things up with. Drawn as a chip at the ruler's
//! head with a hairline down the lanes, renamed in place, dragged along
//! the ruler, and snapped to when the timeline snaps. See
//! `concat_doc::commands::markers` for what the document does with them.
//!
//! A clip's own markers ride the clip and are not these.

use concat_doc::model::{Color, MarkerId};

use super::*;

/// A document colour as the window draws it.
fn swatch(color: Color) -> slint::Color {
    slint::Color::from_argb_u8(color.a, color.r, color.g, color.b)
}

/// What a new marker is called: "Marker 1", counting from the markers
/// already on the timeline so two never share a name by accident. The
/// person renames it in place, and often does.
fn next_name(taken: &[String]) -> String {
    let mut n = taken.len() + 1;
    loop {
        let name = i18n::tf("markers.nth", &[&n.to_string()]);
        if !taken.contains(&name) {
            return name;
        }
        n += 1;
    }
}

impl Studio {
    /// Every marker of the timeline showing, earliest first: the document
    /// keeps them in order, so this is the order they are drawn in.
    fn markers(&self) -> Vec<concat_doc::model::Marker> {
        doc_view::sequence(self.doc()).map_or_else(Vec::new, |sequence| {
            sequence
                .markers
                .iter()
                .filter_map(|entry| entry.known().cloned())
                .collect()
        })
    }

    /// The marker rail's rows.
    pub(super) fn marker_rows(&self) -> Vec<MarkerData> {
        self.markers()
            .into_iter()
            .map(|marker| MarkerData {
                id: marker.id.to_string().into(),
                at: doc_view::secs(marker.at) as f32,
                name: marker.name.into(),
                colour: marker.color.map_or(slint::Color::default(), swatch),
                own_colour: marker.color.is_none(),
            })
            .collect()
    }

    /// Every marker of the timeline showing, in seconds: what a dragged
    /// edge, a split or the playhead snaps to beside the cuts and the
    /// beats, when the timeline snaps.
    pub(super) fn timeline_markers(&self) -> Vec<f64> {
        self.markers()
            .into_iter()
            .map(|marker| doc_view::secs(marker.at))
            .collect()
    }

    /// A marker where the playhead stands, named after those already
    /// there. The ruler puts it straight into a rename.
    pub(crate) fn add_marker_at_playhead(&mut self) {
        let taken: Vec<String> = self
            .markers()
            .into_iter()
            .map(|marker| marker.name)
            .collect();
        let at = doc_view::tick(self.playhead as f64);
        self.apply(Command::AddMarker {
            at,
            name: next_name(&taken),
        });
    }

    /// A marker dragged along the ruler.
    pub(crate) fn move_marker(&mut self, id: &str, to: f32) {
        let Some(marker) = doc_view::parse::<MarkerId>(id) else {
            return;
        };
        self.apply(Command::MoveMarker {
            marker,
            at: doc_view::tick(to.max(0.0) as f64),
        });
    }

    /// A marker clicked: the playhead goes to it, which is what a marker
    /// is for.
    pub(crate) fn open_marker(&mut self, id: &str) {
        let Some(marker) = doc_view::parse::<MarkerId>(id) else {
            return;
        };
        let Some(at) = self
            .markers()
            .into_iter()
            .find(|held| held.id == marker)
            .map(|held| doc_view::secs(held.at))
        else {
            return;
        };
        self.scrub(at as f32);
    }

    /// A marker renamed in place on the ruler.
    pub(crate) fn rename_marker(&mut self, id: &str, name: &str) {
        // Whichever way the field was opened, it is closed now.
        self.renaming_marker = None;
        let Some(marker) = doc_view::parse::<MarkerId>(id) else {
            return;
        };
        self.apply(Command::RenameMarker {
            marker,
            name: name.to_owned(),
        });
    }

    /// One marker off the timeline.
    pub(crate) fn remove_marker(&mut self, id: &str) {
        let Some(marker) = doc_view::parse::<MarkerId>(id) else {
            return;
        };
        self.apply(Command::RemoveMarkers {
            markers: vec![marker],
        });
    }

    /// Every marker off the timeline showing, as one step to undo.
    pub(crate) fn remove_all_markers(&mut self) {
        let markers: Vec<MarkerId> = self.markers().into_iter().map(|marker| marker.id).collect();
        if markers.is_empty() {
            return;
        }
        self.apply(Command::RemoveMarkers { markers });
    }

    /// The playhead to the nearest marker behind it, or ahead with
    /// `forward`. Nothing where there is none that way.
    pub(crate) fn step_to_marker(&mut self, forward: bool) {
        let here = self.playhead as f64;
        // A marker within a frame of the playhead is the one we are on,
        // not the one to step to.
        let edge = 1.0 / self.frame_rate().max(1.0) as f64 / 2.0;
        let found = if forward {
            self.timeline_markers()
                .into_iter()
                .find(|at| *at > here + edge)
        } else {
            self.timeline_markers()
                .into_iter()
                .rfind(|at| *at < here - edge)
        };
        if let Some(at) = found {
            self.scrub(at as f32);
        }
    }
}

impl Studio {
    /// Opens the ruler's menu on a marker. The rows are built where the
    /// clip's and the bin card's are; this only remembers which marker
    /// was asked about, as `clip_context` remembers which clip.
    pub(crate) fn marker_menu(&mut self, id: &str) {
        self.menu_token += 1;
        self.menu_media = None;
        self.menu_target = None;
        self.menu_marker = doc_view::parse::<MarkerId>(id)
            .filter(|marker| self.markers().iter().any(|held| held.id == *marker))
            .map(|_| id.to_owned());
    }

    /// A marker's rows in that menu.
    pub(super) fn marker_menu_rows(&self, id: &str) -> Vec<MenuItemData> {
        if doc_view::parse::<MarkerId>(id).is_none() {
            return Vec::new();
        }
        let action = |id: &str, label: String, glyph: Glyph, danger: bool| MenuItemData {
            id: id.into(),
            label: label.into(),
            kind: MenuRow::Action,
            glyph,
            shortcut: "".into(),
            enabled: true,
            danger,
            checkable: false,
            checked: false,
        };
        vec![
            action("marker-rename", t("markers.rename"), Glyph::None, false),
            action("marker-remove", t("markers.remove"), Glyph::None, true),
            action(
                "marker-remove-all",
                t("markers.removeAll"),
                Glyph::None,
                true,
            ),
        ]
    }

    /// One of those rows chosen.
    pub(crate) fn marker_action(&mut self, id: &str, action: &str) {
        match action {
            // The rename happens in the ruler's own field, which the chip
            // opens when it is told which marker is being renamed.
            "marker-rename" => self.renaming_marker = Some(id.to_owned()),
            "marker-remove" => self.remove_marker(id),
            "marker-remove-all" => self.remove_all_markers(),
            _ => {}
        }
    }
}
