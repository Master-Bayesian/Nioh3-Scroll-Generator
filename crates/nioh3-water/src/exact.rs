//! Lossless factor elimination for non-linear, externally scored objectives.
//! Uses the same equipment-mask join, set families and one-bit discount as
//! the nine-axis solver. Each edge closes a whole set or neutral slot family.
//! The client supplies a homomorphic enclosure, never an approximate score.
pub use super::factors::Group;
use super::reduce::{join, key_idx, DISCOUNT, JOIN_SLOTS, KEY_SPACE};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};

pub const GEAR: u16 = JOIN_SLOTS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidFactor,
    CountOverflow,
    TooManyNodes,
    InvalidCertificate,
    Budget,
    Cancelled,
}

#[derive(Clone, Copy, Debug)]
pub struct DiagramLimits<'a> {
    pub max_nodes: usize,
    pub max_work: u64,
    pub cancel: Option<&'a AtomicBool>,
}
impl Default for DiagramLimits<'_> {
    fn default() -> Self {
        Self {
            max_nodes: 250_000,
            max_work: 20_000_000,
            cancel: None,
        }
    }
}

/// All alternatives in a bucket occupy exactly the same positions and
/// supply the same reduction bit. Count includes all merged physical rows.
#[derive(Clone, Debug)]
pub struct Bucket<T, H> {
    pub mask: u16,
    pub credit: bool,
    pub count: u128,
    pub hull: H,
    pub choices: T,
}
impl<T, H> Bucket<T, H> {
    fn key(&self) -> u16 {
        self.mask | if self.credit { DISCOUNT } else { 0 }
    }
}
/// include encloses a union. product encloses all independent joins.
/// order affects only the order of visits and cannot drop a branch.
pub trait Algebra {
    type Hull: Copy;
    fn identity(&self) -> Self::Hull;
    fn product(&self, a: &Self::Hull, b: &Self::Hull) -> Self::Hull;
    fn include(&self, a: &mut Self::Hull, b: &Self::Hull);
    fn order(&self, h: &Self::Hull) -> i64;
}
pub type Id = NonZeroU32;
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub bucket: u32,
    pub child: Id,
}
#[derive(Clone, Debug)]
pub struct Node<H> {
    pub count: u128,
    pub hull: H,
    pub edges: Box<[Edge]>,
}
pub struct Diagram<T, H> {
    pub options: Vec<Bucket<T, H>>,
    nodes: Vec<Node<H>>,
    pub root: Option<Id>,
}
const NONE: u32 = u32::MAX;
struct Layer {
    start: u32,
    end: u32,
    possible: u16,
    cache: Vec<u32>,
}
impl<T, H: Copy> Diagram<T, H> {
    pub fn get(&self, id: Id) -> &Node<H> {
        &self.nodes[id.get() as usize - 1]
    }
    pub fn nodes(&self) -> usize {
        self.nodes.len()
    }
    pub fn count(&self) -> u128 {
        self.root.map_or(0, |id| self.get(id).count)
    }
    /// Split the two mutually exclusive hypotheses. Some(true) is
    /// represented by credit=true and fixed=false until a source is seen.
    pub fn build<A: Algebra<Hull = H>>(
        factors: Vec<Vec<Bucket<T, H>>>,
        algebra: &A,
        credit: bool,
        fixed: bool,
    ) -> Result<Self, Error> {
        Self::build_with(factors, algebra, credit, fixed, DiagramLimits::default())
    }
    pub fn build_with<A: Algebra<Hull = H>>(
        factors: Vec<Vec<Bucket<T, H>>>,
        algebra: &A,
        credit: bool,
        fixed: bool,
        limits: DiagramLimits<'_>,
    ) -> Result<Self, Error> {
        if limits
            .cancel
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(Error::Cancelled);
        }
        if factors.len() > 256 {
            return Err(Error::Budget);
        }
        let mut options = Vec::new();
        let mut layers = Vec::with_capacity(factors.len());
        let mut work = 0u64;
        for factor in factors {
            let start = options.len() as u32;
            let mut possible = 0;
            for b in factor {
                work = work.checked_add(1).ok_or(Error::Budget)?;
                if work > limits.max_work {
                    return Err(Error::Budget);
                }
                if b.mask & !GEAR != 0 || b.count == 0 {
                    return Err(Error::InvalidFactor);
                }
                if b.credit && !credit {
                    continue;
                }
                possible |= b.key();
                options.push(b);
            }
            let end = u32::try_from(options.len()).map_err(|_| Error::TooManyNodes)?;
            layers.push(Layer {
                start,
                end,
                possible,
                cache: vec![NONE; KEY_SPACE],
            });
        }
        let mut support = 0;
        for layer in layers.iter_mut().rev() {
            support |= layer.possible;
            layer.possible = support;
        }
        let nodes = vec![Node {
            count: 1,
            hull: algebra.identity(),
            edges: Box::default(),
        }];
        let mut graph = Self {
            options,
            nodes,
            root: None,
        };
        let target = GEAR | if credit { DISCOUNT } else { 0 };
        if !fixed || credit {
            graph.root = graph.compile(
                &mut layers,
                algebra,
                if fixed { DISCOUNT } else { 0 },
                target,
                &limits,
                &mut work,
            )?;
        }
        Ok(graph)
    }
    fn compile<A: Algebra<Hull = H>>(
        &mut self,
        layers: &mut [Layer],
        a: &A,
        key: u16,
        target: u16,
        limits: &DiagramLimits<'_>,
        work: &mut u64,
    ) -> Result<Option<Id>, Error> {
        if (*work & 255) == 0
            && limits
                .cancel
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(Error::Cancelled);
        }
        let Some((layer, rest)) = layers.split_first_mut() else {
            return Ok(if key == target {
                NonZeroU32::new(1)
            } else {
                None
            });
        };
        if target & !(key | layer.possible) != 0 {
            return Ok(None);
        }
        let cell = &mut layer.cache[key_idx(key)];
        if *cell != NONE {
            return Ok(Id::new(*cell));
        }
        let mut count = 0u128;
        let mut hull = None;
        let mut edges = Vec::new();
        for idx in layer.start..layer.end {
            *work = work.checked_add(1).ok_or(Error::Budget)?;
            if *work > limits.max_work {
                return Err(Error::Budget);
            }
            let Some(next) = join(key, self.options[idx as usize].key()) else {
                continue;
            };
            let Some(child) = self.compile(rest, a, next, target, limits, work)? else {
                continue;
            };
            let bucket = &self.options[idx as usize];
            let tail = self.get(child);
            let paths = bucket
                .count
                .checked_mul(tail.count)
                .ok_or(Error::CountOverflow)?;
            count = count.checked_add(paths).ok_or(Error::CountOverflow)?;
            let part = a.product(&bucket.hull, &tail.hull);
            match &mut hull {
                Some(h) => a.include(h, &part),
                None => hull = Some(part),
            }
            edges.push((a.order(&part), Edge { bucket: idx, child }));
        }
        let Some(hull) = hull else {
            *cell = 0;
            return Ok(None);
        };
        if self.nodes.len() >= limits.max_nodes {
            return Err(Error::Budget);
        }
        edges.sort_unstable_by(|(va, ea), (vb, eb)| {
            vb.cmp(va).then_with(|| ea.bucket.cmp(&eb.bucket))
        });
        let edges = edges.into_iter().map(|(_, e)| e).collect();
        self.nodes.push(Node { count, hull, edges });
        let id = u32::try_from(self.nodes.len()).map_err(|_| Error::TooManyNodes)?;
        if id == NONE {
            return Err(Error::TooManyNodes);
        }
        *cell = id;
        Ok(Id::new(id))
    }
}

/// Partition of physical assignments. A representative is a real plan
/// scored by the caller, and may stand for several score-equivalent plans.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Proof {
    pub leaves: u128,
    pub equivalent: u128,
    pub dominated: u128,
    pub bounded: u128,
    pub infeasible: u128,
}
impl Proof {
    pub fn total(self) -> Option<u128> {
        self.leaves
            .checked_add(self.equivalent)?
            .checked_add(self.dominated)?
            .checked_add(self.bounded)?
            .checked_add(self.infeasible)
    }
    pub fn verify(self, n: u128) -> Result<(), Error> {
        if self.total() != Some(n) {
            return Err(Error::InvalidCertificate);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Add;
    impl Algebra for Add {
        type Hull = i64;
        fn identity(&self) -> i64 {
            0
        }
        fn product(&self, a: &i64, b: &i64) -> i64 {
            a + b
        }
        fn include(&self, a: &mut i64, b: &i64) {
            *a = (*a).max(*b);
        }
        fn order(&self, h: &i64) -> i64 {
            *h
        }
    }
    fn bucket(mask: u16, credit: bool, count: u128, hull: i64) -> Bucket<(), i64> {
        Bucket {
            mask,
            credit,
            count,
            hull,
            choices: (),
        }
    }
    #[test]
    fn disjoint_physical_counts_and_overlapping_reductions() -> Result<(), Error> {
        let f = vec![
            vec![
                bucket(1, false, 7, 1),
                bucket(1, true, 2, 2),
                bucket(3, false, 5, 12),
            ],
            vec![
                bucket(2, true, 3, 3),
                bucket(2, false, 5, 8),
                bucket(0, false, 1, 0),
            ],
            vec![bucket(GEAR ^ 3, false, 3, 11)],
        ];
        let on = Diagram::build(f.clone(), &Add, true, false)?;
        let off = Diagram::build(f.clone(), &Add, false, false)?;
        assert_eq!(on.count(), (7 * 3 + 2 * 8) * 3);
        assert_eq!(off.count(), (7 * 5 + 5) * 3);
        assert_eq!(on.root.map(|r| on.get(r).hull), Some(21));
        assert_eq!(off.root.map(|r| off.get(r).hull), Some(23));
        assert_eq!(
            Diagram::build(f, &Add, true, true)?.count(),
            on.count() + off.count()
        );
        Ok(())
    }
    #[test]
    fn an_unaccounted_branch_or_overflow_is_a_failure() {
        let mut p = Proof {
            leaves: 1,
            equivalent: 5,
            dominated: 3,
            bounded: 7,
            infeasible: 2,
        };
        assert!(p.verify(18).is_ok());
        assert_eq!(p.verify(17), Err(Error::InvalidCertificate));
        p.bounded = u128::MAX;
        assert!(p.verify(18).is_err());
    }
    #[test]
    fn budget_and_cancellation_stop_diagram_construction() {
        let f = vec![
            vec![bucket(1, false, 7, 1), bucket(3, false, 5, 12)],
            vec![
                bucket(GEAR ^ 3, false, 3, 11),
                bucket(GEAR ^ 1, false, 2, 4),
            ],
        ];
        let cancel = AtomicBool::new(true);
        assert_eq!(
            Diagram::build_with(
                f.clone(),
                &Add,
                false,
                false,
                DiagramLimits {
                    cancel: Some(&cancel),
                    ..DiagramLimits::default()
                }
            )
            .err(),
            Some(Error::Cancelled)
        );
        assert_eq!(
            Diagram::build_with(
                f,
                &Add,
                false,
                false,
                DiagramLimits {
                    max_work: 2,
                    ..DiagramLimits::default()
                }
            )
            .err(),
            Some(Error::Budget)
        );
    }
}
