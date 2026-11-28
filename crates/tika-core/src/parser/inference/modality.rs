// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.parser.inference.Modality`.

use std::fmt;

use super::InputKind;

/// `Modality`: what an engine is shown for a unit, and so what a vector
/// stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modality {
    Text,
    Visual,
    Audio,
}

impl Modality {
    /// `implied(kind)`: the one modality an input kind implies; `None` for
    /// `MEDIA`, whose bindings must say.
    pub fn implied(kind: InputKind) -> Option<Modality> {
        match kind {
            InputKind::Text => Some(Modality::Text),
            InputKind::Images | InputKind::Pages => Some(Modality::Visual),
            InputKind::Media => None,
        }
    }

    /// The Java constant's name.
    pub fn name(self) -> &'static str {
        match self {
            Modality::Text => "TEXT",
            Modality::Visual => "VISUAL",
            Modality::Audio => "AUDIO",
        }
    }
}

impl fmt::Display for Modality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
