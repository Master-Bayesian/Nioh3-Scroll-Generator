//! Layout selection and exact executable bindings for the Player Editor.
use crate::character::{
    CharacterLayout, CURRENT_CHARACTER_LAYOUT, PC_V30002_CHARACTER_LAYOUT,
    PC_V30101_CHARACTER_LAYOUT,
};
use crate::{pc30001, INVENTORY_EXECUTABLE_SHA256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBuild {
    Pc202,
    Pc30002,
    Pc30101,
}

/// Distinguish unknown layouts from non-reference executables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingMismatch {
    Version,
    Fingerprint,
}

impl PlayerBuild {
    fn profile(version: &str) -> Result<(Self, &'static str), BindingMismatch> {
        Ok(match version {
            "2.0.2.0" => (Self::Pc202, INVENTORY_EXECUTABLE_SHA256),
            pc30001::V30002_VERSION => (Self::Pc30002, pc30001::V30002_SHA256),
            pc30001::V30101_VERSION => (Self::Pc30101, pc30001::V30101_SHA256),
            _ => return Err(BindingMismatch::Version),
        })
    }

    /// Select a candidate layout only. Live checks and write consent are separate.
    pub fn for_version(version: &str) -> Result<Self, BindingMismatch> {
        Self::profile(version).map(|(build, _)| build)
    }

    pub fn check(version: &str, sha256: &str) -> Result<Self, BindingMismatch> {
        let (build, reference) = Self::profile(version)?;
        if sha256.eq_ignore_ascii_case(reference) {
            Ok(build)
        } else {
            Err(BindingMismatch::Fingerprint)
        }
    }

    pub fn verified(version: &str, sha256: &str) -> Option<Self> {
        Self::check(version, sha256).ok()
    }

    pub const fn is_pc3(self) -> bool {
        matches!(self, Self::Pc30002 | Self::Pc30101)
    }

    pub const fn pc3_build(self) -> Option<pc30001::Pc3Build> {
        match self {
            Self::Pc202 => None,
            Self::Pc30002 => Some(pc30001::Pc3Build::V30002),
            Self::Pc30101 => Some(pc30001::Pc3Build::V30101),
        }
    }

    pub(crate) fn character_layout(self) -> CharacterLayout {
        match self {
            Self::Pc202 => CURRENT_CHARACTER_LAYOUT,
            Self::Pc30002 => PC_V30002_CHARACTER_LAYOUT,
            Self::Pc30101 => PC_V30101_CHARACTER_LAYOUT,
        }
    }

    pub(crate) const fn wrapper_rva(self) -> u64 {
        match self {
            Self::Pc202 => 0x4751860,
            Self::Pc30002 => 0x4eb50d0,
            Self::Pc30101 => 0x4eba0e0,
        }
    }

    pub(crate) const fn shrine_slot_rva(self) -> Option<u64> {
        match self {
            Self::Pc202 => None,
            Self::Pc30002 => Some(0x4eb4d20),
            Self::Pc30101 => Some(0x4eb9d30),
        }
    }

    pub(crate) const fn claim_map_offset(self) -> Option<u64> {
        match self {
            Self::Pc202 => None,
            Self::Pc30002 => Some(0x5e90),
            Self::Pc30101 => Some(0x5e98),
        }
    }

    pub(crate) const fn prestige_maps(self) -> (u64, u64) {
        match self {
            Self::Pc202 => (0x5e68, 0x5ea8),
            Self::Pc30002 => (0x5ed0, 0x5f10),
            Self::Pc30101 => (0x5ed8, 0x5f18),
        }
    }

    pub(crate) const fn sequence_offset(self) -> u64 {
        match self {
            Self::Pc202 => 0x62d0,
            Self::Pc30002 => 0x6338,
            Self::Pc30101 => 0x6340,
        }
    }

    pub(crate) const fn glory_offset(self) -> u64 {
        match self {
            Self::Pc202 => 0x62dc,
            Self::Pc30002 => 0x6344,
            Self::Pc30101 => 0x634c,
        }
    }

    pub(crate) const fn clan_offset(self) -> u64 {
        match self {
            Self::Pc202 => 0x62e0,
            Self::Pc30002 => 0x6348,
            Self::Pc30101 => 0x6350,
        }
    }

    pub(crate) const fn player_level_offset(self) -> Option<u64> {
        match self {
            Self::Pc202 => None,
            Self::Pc30002 => Some(0x6a50),
            Self::Pc30101 => Some(0x6a60),
        }
    }

    pub(crate) const fn merchant_spent_offset(self) -> Option<u64> {
        match self {
            Self::Pc202 | Self::Pc30002 => None,
            Self::Pc30101 => Some(0x5e7c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc30101_player_offsets_and_build_bindings_match_verified_shifts() {
        assert_eq!(
            PlayerBuild::verified(pc30001::V30002_VERSION, pc30001::V30002_SHA256),
            Some(PlayerBuild::Pc30002)
        );
        assert_eq!(
            PlayerBuild::verified(pc30001::V30101_VERSION, pc30001::V30101_SHA256),
            Some(PlayerBuild::Pc30101)
        );
        let b302 = PlayerBuild::Pc30002;
        let b311 = PlayerBuild::Pc30101;
        assert_eq!(
            PlayerBuild::verified(pc30001::V30101_VERSION, pc30001::V30002_SHA256),
            None
        );
        assert_eq!(b302.wrapper_rva(), 0x4eb50d0);
        assert_eq!(b311.wrapper_rva(), 0x4eba0e0);
        assert_eq!(b302.shrine_slot_rva(), Some(0x4eb4d20));
        assert_eq!(b311.shrine_slot_rva(), Some(0x4eb9d30));
        assert_eq!(b302.claim_map_offset(), Some(0x5e90));
        assert_eq!(b311.claim_map_offset(), Some(0x5e98));
        assert_eq!(b302.prestige_maps(), (0x5ed0, 0x5f10));
        assert_eq!(b311.prestige_maps(), (0x5ed8, 0x5f18));
        assert_eq!(b302.sequence_offset(), 0x6338);
        assert_eq!(b311.sequence_offset(), 0x6340);
        assert_eq!(b302.glory_offset(), 0x6344);
        assert_eq!(b311.glory_offset(), 0x634c);
        assert_eq!(b302.clan_offset(), 0x6348);
        assert_eq!(b311.clan_offset(), 0x6350);
        assert_eq!(b302.player_level_offset(), Some(0x6a50));
        assert_eq!(b311.player_level_offset(), Some(0x6a60));
        assert_eq!(b302.merchant_spent_offset(), None);
        assert_eq!(b311.merchant_spent_offset(), Some(0x5e7c));
        assert_eq!(pc30001::Pc3Build::V30002.menu_parent_vt_128(), 0x325140);
        assert_eq!(pc30001::Pc3Build::V30101.menu_parent_vt_128(), 0x3251E0);
    }
}
