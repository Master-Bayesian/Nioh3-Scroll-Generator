//! Explicit equipment identities and reviewed mark transitions.
use super::{
    equipment_is_worn, equipment_slot_is_empty, equipment_unlock::regions, u16_at, u32_at,
    EQUIPMENT_RECORD_BYTES,
};
use crate::codec::{patch_user_checksum, verify_user_checksum, USER_CHECKSUM_VALUE_OFFSET};
use crate::layout::{
    record_marks, set_record_marks, RECORD_FAVORITE_FLAG, RECORD_LOCK_FLAG,
    STOREHOUSE_EQUIPMENT_STRIDE,
};
use crate::SaveReadError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    Bag,
    Storehouse,
}

impl Container {
    fn stride(self) -> usize {
        match self {
            Self::Bag => EQUIPMENT_RECORD_BYTES,
            Self::Storehouse => STOREHOUSE_EQUIPMENT_STRIDE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Unlock,
    Lock,
    Favorite,
    Unfavorite,
}

impl Action {
    fn marks(self) -> (Option<bool>, Option<bool>) {
        match self {
            Self::Unlock => (Some(false), None),
            Self::Lock => (Some(true), None),
            Self::Favorite => (Some(true), Some(true)),
            Self::Unfavorite => (None, Some(false)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub exclude_equipped: bool,
    pub exclude_favorites: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub container: Container,
    pub slot: usize,
    pub item_id: u16,
    pub inventory_key: u32,
    pub serial: String,
    pub record_sha256: String,
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
impl Target {
    fn from_record(container: Container, slot: usize, r: &[u8]) -> Self {
        Self {
            container,
            slot,
            item_id: u16_at(r, 0),
            inventory_key: u32_at(r, 0x1c),
            serial: u32_at(r, 0x28).to_string(),
            record_sha256: digest(r),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Error {
    EmptyTargets,
    DuplicateTarget,
    StaleTarget,
    StorehouseUnavailable,
    CapabilityUnsupported,
    ReviewMismatch,
    NoEligibleTargets,
}
impl Error {
    pub fn code(self) -> &'static str {
        match self {
            Self::EmptyTargets => "EQUIPMENT_BATCH_EMPTY_TARGETS",
            Self::DuplicateTarget => "EQUIPMENT_BATCH_DUPLICATE_TARGET",
            Self::StaleTarget => "EQUIPMENT_BATCH_STALE_TARGET",
            Self::StorehouseUnavailable => "EQUIPMENT_BATCH_STOREHOUSE_UNAVAILABLE",
            Self::CapabilityUnsupported => "EQUIPMENT_BATCH_CAPABILITY_UNSUPPORTED",
            Self::ReviewMismatch => "EQUIPMENT_BATCH_REVIEW_MISMATCH",
            Self::NoEligibleTargets => "EQUIPMENT_BATCH_NO_ELIGIBLE_TARGETS",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exclusion {
    Equipped,
    Favorite,
    StorehouseUnavailable,
    UnknownIdentity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Transitions {
    pub lock_cleared: usize,
    pub lock_set: usize,
    pub favorite_set: usize,
    pub favorite_cleared: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    pub selected: usize,
    pub eligible: usize,
    pub excluded: usize,
    pub unchanged: usize,
    pub exclusions: BTreeMap<Exclusion, usize>,
    pub transitions: Transitions,
    pub targets: Vec<Target>,
}

pub struct Records<'a> {
    pub bag: &'a [u8],
    pub storehouse: Option<&'a [u8]>,
}
impl<'a> Records<'a> {
    pub fn save(plain: &'a [u8]) -> Result<Self, SaveReadError> {
        let (bag, store) = regions(plain)?;
        Ok(Self {
            bag: &plain[bag],
            storehouse: store.map(|r| &plain[r]),
        })
    }
    pub fn rows(&self) -> impl Iterator<Item = (Target, &'a [u8])> {
        [
            (Container::Bag, self.bag),
            (Container::Storehouse, self.storehouse.unwrap_or_default()),
        ]
        .into_iter()
        .flat_map(|(c, bytes)| {
            bytes
                .chunks_exact(c.stride())
                .enumerate()
                .filter(|(_, r)| !equipment_slot_is_empty(r))
                .map(move |(i, r)| (Target::from_record(c, i, r), r))
        })
    }
    pub fn review(
        &self,
        action: Action,
        policy: Policy,
        targets: &[Target],
    ) -> Result<Review, Error> {
        if targets.is_empty() {
            return Err(Error::EmptyTargets);
        }
        let mut seen = BTreeSet::new();
        let mut result = Review {
            selected: targets.len(),
            eligible: 0,
            excluded: 0,
            unchanged: 0,
            exclusions: [
                Exclusion::Equipped,
                Exclusion::Favorite,
                Exclusion::StorehouseUnavailable,
                Exclusion::UnknownIdentity,
            ]
            .map(|e| (e, 0))
            .into(),
            transitions: Transitions::default(),
            targets: vec![],
        };
        let (lock, fav) = action.marks();
        for t in targets {
            if !seen.insert((t.container, t.slot)) {
                return Err(Error::DuplicateTarget);
            }
            let bytes = match t.container {
                Container::Bag => self.bag,
                Container::Storehouse => self.storehouse.ok_or(Error::StorehouseUnavailable)?,
            };
            let r = bytes
                .chunks_exact(t.container.stride())
                .nth(t.slot)
                .ok_or(Error::StaleTarget)?;
            if equipment_slot_is_empty(r)
                || t.inventory_key == 0
                || t.serial == "0"
                || *t != Target::from_record(t.container, t.slot, r)
            {
                return Err(Error::StaleTarget);
            }
            let m = record_marks(r).ok_or(Error::StaleTarget)?;
            let equipped =
                policy.exclude_equipped && t.container == Container::Bag && equipment_is_worn(r);
            let favorite = policy.exclude_favorites && m.favorite;
            if equipped || favorite {
                result.excluded += 1;
                for (reason, active) in [
                    (Exclusion::Equipped, equipped),
                    (Exclusion::Favorite, favorite),
                ] {
                    *result.exclusions.entry(reason).or_default() += usize::from(active);
                }
                continue;
            }
            let dl = lock.is_some_and(|v| v != m.locked);
            let df = fav.is_some_and(|v| v != m.favorite);
            if !dl && !df {
                result.unchanged += 1;
                continue;
            }
            result.transitions.lock_cleared += usize::from(dl && m.locked);
            result.transitions.lock_set += usize::from(dl && !m.locked);
            result.transitions.favorite_cleared += usize::from(df && m.favorite);
            result.transitions.favorite_set += usize::from(df && !m.favorite);
            result.targets.push(t.clone());
        }
        result.targets.sort_by_key(|t| (t.container, t.slot));
        result.eligible = result.targets.len();
        Ok(result)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenReview {
    source: String,
    action: Action,
    policy: Policy,
    selected: Vec<Target>,
    review: Review,
}
impl FrozenReview {
    pub fn freeze(
        plain: &[u8],
        action: Action,
        policy: Policy,
        selected: Vec<Target>,
    ) -> Result<Self, Error> {
        let review = Records::save(plain)
            .map_err(|_| Error::StaleTarget)?
            .review(action, policy, &selected)?;
        if review.eligible == 0 {
            return Err(Error::NoEligibleTargets);
        }
        Ok(Self {
            source: digest(plain),
            action,
            policy,
            selected,
            review,
        })
    }
    pub fn summary(&self) -> &Review {
        &self.review
    }
    pub fn apply(&self, plain: &[u8]) -> Result<(Vec<u8>, (u32, u32)), SaveReadError> {
        let mismatch = || SaveReadError::InvalidTransform {
            message: Error::ReviewMismatch.code().into(),
        };
        if digest(plain) != self.source
            || self.review.targets.is_empty()
            || Records::save(plain)?
                .review(self.action, self.policy, &self.selected)
                .map_err(|_| mismatch())?
                != self.review
        {
            return Err(mismatch());
        }
        let (bag, store) = regions(plain)?;
        let mut out = plain.to_vec();
        let (lock, fav) = self.action.marks();
        let mut cursor = 0;
        let mut ordered: Vec<_> = self.review.targets.iter().collect();
        ordered.sort_by_key(|t| {
            (
                match t.container {
                    Container::Bag => bag.start,
                    Container::Storehouse => store.as_ref().map_or(usize::MAX, |r| r.start),
                },
                t.slot,
            )
        });
        for t in ordered {
            let base = match t.container {
                Container::Bag => bag.start,
                Container::Storehouse => store.as_ref().ok_or_else(mismatch)?.start,
            };
            let start = base + t.slot * t.container.stride();
            let at = start + 0x18;
            set_record_marks(&mut out[start..start + t.container.stride()], lock, fav)
                .ok_or_else(mismatch)?;
            let mut expected = u32_at(plain, at);
            for (mask, value) in [(RECORD_LOCK_FLAG, lock), (RECORD_FAVORITE_FLAG, fav)] {
                if let Some(v) = value {
                    expected = if v { expected | mask } else { expected & !mask }
                }
            }
            if out[cursor..at] != plain[cursor..at] || u32_at(&out, at) != expected {
                return Err(mismatch());
            }
            cursor = at + 4;
        }
        if out[cursor..] != plain[cursor..] {
            return Err(mismatch());
        }
        let checksum = patch_user_checksum(&mut out)?;
        verify_user_checksum(&out)?;
        if u32_at(&out, USER_CHECKSUM_VALUE_OFFSET) != checksum.1 {
            return Err(mismatch());
        }
        Ok((out, checksum))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::equipment_unlock::tests::fixture;
    use crate::UserLayout;
    type ResultTest = Result<(), Box<dyn std::error::Error>>;
    const ALL: Policy = Policy {
        exclude_equipped: false,
        exclude_favorites: false,
    };
    fn sample() -> Result<Vec<u8>, SaveReadError> {
        let layout = UserLayout::Pc30001;
        let (mut bytes, store) = fixture(layout)?;
        for (index, start) in [
            layout.equipment_start(),
            layout.equipment_start() + 240,
            store,
        ]
        .into_iter()
        .enumerate()
        {
            bytes[start + 0x1c] = 1 + index as u8;
            bytes[start + 0x28] = 11 + index as u8;
        }
        bytes[layout.equipment_start() + 0x1a] &= !2;
        patch_user_checksum(&mut bytes)?;
        Ok(bytes)
    }
    fn targets(bytes: &[u8]) -> Result<Vec<Target>, SaveReadError> {
        Ok(Records::save(bytes)?.rows().map(|(t, _)| t).collect())
    }
    #[test]
    fn worn_bag_target_requires_policy_review_for_each_action() -> ResultTest {
        let mut bytes = sample()?;
        for action in [
            Action::Unfavorite,
            Action::Unlock,
            Action::Lock,
            Action::Favorite,
        ] {
            let records = Records::save(&bytes)?;
            let (worn, _) = records
                .rows()
                .find(|(t, r)| t.container == Container::Bag && equipment_is_worn(r))
                .ok_or("missing worn fixture")?;
            let policy = Policy {
                exclude_equipped: true,
                exclude_favorites: action == Action::Unlock,
            };
            let selected = vec![worn];
            let excluded = records
                .review(action, policy, &selected)
                .map_err(Error::code)?;
            assert_eq!(excluded.exclusions[&Exclusion::Equipped], 1);
            assert!(excluded.targets.is_empty());
            let opted_in = Policy {
                exclude_equipped: false,
                ..policy
            };
            let reviewed = records
                .review(action, opted_in, &selected)
                .map_err(Error::code)?;
            assert_eq!(reviewed.targets, selected);
            let plan =
                FrozenReview::freeze(&bytes, action, opted_in, selected).map_err(Error::code)?;
            (bytes, _) = plan.apply(&bytes)?;
        }
        Ok(())
    }

    #[test]
    fn masks_and_exclusions() -> ResultTest {
        let mut bytes = sample()?;
        let policy = Policy {
            exclude_equipped: true,
            exclude_favorites: true,
        };
        let summary = Records::save(&bytes)?
            .review(Action::Unlock, policy, &targets(&bytes)?)
            .map_err(Error::code)?;
        assert_eq!(
            (summary.selected, summary.eligible, summary.excluded),
            (3, 1, 2)
        );
        assert_eq!(summary.exclusions[&Exclusion::Favorite], 2);
        assert_eq!(summary.exclusions[&Exclusion::Equipped], 1);
        for (action, locked, favorite) in [
            (Action::Unlock, false, None),
            (Action::Favorite, true, Some(true)),
            (Action::Unfavorite, true, Some(false)),
            (Action::Unlock, false, Some(false)),
            (Action::Lock, true, Some(false)),
        ] {
            let plan =
                FrozenReview::freeze(&bytes, action, ALL, targets(&bytes)?).map_err(Error::code)?;
            let (next, _) = plan.apply(&bytes)?;
            verify_user_checksum(&next)?;
            for (t, r) in Records::save(&next)?.rows() {
                let m = record_marks(r).ok_or("missing marks")?;
                assert_eq!(m.locked, locked);
                assert_eq!(m.favorite, favorite.unwrap_or(t.inventory_key != 1));
            }
            bytes = next;
        }
        assert_eq!(
            FrozenReview::freeze(&bytes, Action::Lock, ALL, targets(&bytes)?),
            Err(Error::NoEligibleTargets)
        );
        Ok(())
    }
    #[test]
    fn fail_closed() -> ResultTest {
        let mut bytes = sample()?;
        let mut refs = targets(&bytes)?;
        let plan =
            FrozenReview::freeze(&bytes, Action::Unlock, ALL, refs.clone()).map_err(Error::code)?;
        let check = |targets: &[Target]| {
            Records::save(&bytes)
                .map_err(|_| Error::StaleTarget)?
                .review(Action::Unlock, ALL, targets)
        };
        assert_eq!(check(&[]), Err(Error::EmptyTargets));
        refs.push(refs[0].clone());
        assert_eq!(check(&refs), Err(Error::DuplicateTarget));
        refs.pop();
        for i in 0..5 {
            let mut bad = refs.clone();
            match i {
                0 => bad[2].slot = usize::MAX,
                1 => bad[2].item_id += 1,
                2 => bad[2].inventory_key += 1,
                3 => bad[2].serial.clear(),
                _ => bad[2].record_sha256.clear(),
            }
            assert_eq!(check(&bad), Err(Error::StaleTarget));
        }
        let (_, store) = regions(&bytes)?;
        let start = store.ok_or("missing store")?.start;
        bytes[start + 0x28] += 1;
        assert!(plan.apply(&bytes).is_err());
        assert_eq!(
            Records::save(&bytes)?.review(Action::Unlock, ALL, &refs),
            Err(Error::StaleTarget)
        );
        bytes[start - 8] ^= 1;
        let records = Records::save(&bytes)?;
        assert_eq!(
            records.review(Action::Unlock, ALL, &refs),
            Err(Error::StorehouseUnavailable)
        );
        assert_eq!(
            records
                .review(Action::Unlock, ALL, &refs[..2])
                .map_err(Error::code)?
                .eligible,
            2
        );
        Ok(())
    }
    #[test]
    #[ignore = "Requires a private read-only decrypted PC3 fixture"]
    fn private_replay() -> ResultTest {
        let path = std::env::var("NIOH3_BATCH_FIXTURE")?;
        let bytes = std::fs::read(&path)?;
        let before = digest(&bytes);
        let refs = targets(&bytes)?;
        assert_eq!(
            refs.iter()
                .filter(|t| t.container == Container::Bag)
                .count(),
            1468
        );
        assert_eq!(refs.len(), 1505);
        let plan =
            FrozenReview::freeze(&bytes, Action::Favorite, ALL, refs).map_err(Error::code)?;
        let (out, _) = plan.apply(&bytes)?;
        assert_eq!(
            Records::save(&out)?
                .rows()
                .filter(|(_, r)| record_marks(r).is_some_and(|m| m.favorite && m.locked))
                .count(),
            1505
        );
        assert_eq!(before, digest(&std::fs::read(&path)?));
        Ok(())
    }
}
