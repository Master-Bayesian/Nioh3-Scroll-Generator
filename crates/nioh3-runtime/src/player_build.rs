//! Exact executable bindings for the Player Editor.
use crate::character::{CharacterLayout, CURRENT_CHARACTER_LAYOUT, PC_V30002_CHARACTER_LAYOUT};
use crate::{pc30001, INVENTORY_EXECUTABLE_SHA256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBuild {
    Pc202,
    Pc30002,
}

impl PlayerBuild {
    pub fn verified(version: &str, sha256: &str) -> Option<Self> {
        match version {
            "2.0.2.0" if sha256.eq_ignore_ascii_case(INVENTORY_EXECUTABLE_SHA256) => {
                Some(Self::Pc202)
            }
            pc30001::V30002_VERSION if sha256.eq_ignore_ascii_case(pc30001::V30002_SHA256) => {
                Some(Self::Pc30002)
            }
            _ => None,
        }
    }

    pub(crate) fn character_layout(self) -> CharacterLayout {
        match self {
            Self::Pc202 => CURRENT_CHARACTER_LAYOUT,
            Self::Pc30002 => PC_V30002_CHARACTER_LAYOUT,
        }
    }

    pub(crate) fn wrapper_rva(self) -> u64 {
        match self {
            Self::Pc202 => 0x4751860,
            Self::Pc30002 => 0x4eb50d0,
        }
    }
}
