//! Which UIDs were seen before, in time linear in their octets.
//!
//! A tree over the decoded UIDs of one calendar object and type. Each edge is
//! a part of the UID of a row, so nothing is stored twice. Looking a UID up
//! reads each of its octets once and compares it with at most one other. A
//! sorted map would compare a long common beginning again at every step, and a
//! hash of a fixed function can be made to collide.
//!
//! The names of the definitions of an object are looked up in the same way, with a
//! name in the place of a row, and so are the zones of a row by their names.
use super::{lines::decoded, Row, Zone};
use alloc::{string::String, vec::Vec};
use core::mem;

/// The texts that a tree is over, by their place.
pub(super) trait Texts {
    fn text(&self, place: usize) -> Option<&str>;
}

impl Texts for [Row<'_>] {
    fn text(&self, place: usize) -> Option<&str> {
        self.get(place)?.uid.as_deref()
    }
}

#[derive(Debug, Default)]
pub(super) struct Uids {
    /// The root is the first. No node before the first UID.
    nodes: Vec<Node>,
}

#[derive(Debug, Default)]
struct Node {
    /// The row whose UID ends here.
    row: Option<usize>,
    /// The edge to this node: octets of the UID of that row.
    owner: usize,
    from: usize,
    len: usize,
    children: Children,
}

/// The nodes below one, in the order of the first octets of their edges. Which
/// octets those are is a set of bits, so an octet is looked up and not compared
/// with others.
#[derive(Debug, Default)]
struct Children {
    /// The octets below 128, and the rest.
    set: [u128; 2],
    nodes: Vec<usize>,
}

impl Children {
    /// Whether there is an edge for the octet, and its place in the order.
    fn place(&self, octet: u8) -> (bool, usize) {
        let [low, high] = self.set;
        let (word, before) = if octet < 128 {
            (low, 0)
        } else {
            (high, low.count_ones())
        };
        // The shift is taken modulo 128.
        let bit = 1u128.wrapping_shl(octet.into());
        let below = (word & bit.wrapping_sub(1)).count_ones();
        (word & bit != 0, before.saturating_add(below) as usize)
    }
    fn get(&self, octet: u8) -> Option<usize> {
        let (found, place) = self.place(octet);
        self.nodes.get(place).copied().filter(|_| found)
    }
    /// Add an edge that is not there.
    fn insert(&mut self, octet: u8, node: usize) {
        let (_, place) = self.place(octet);
        self.nodes.insert(place, node);
        let bit = 1u128.wrapping_shl(octet.into());
        let [low, high] = &mut self.set;
        *(if octet < 128 { low } else { high }) |= bit;
    }
}

/// A UID on its way through the tree. It changes nothing until it is added.
#[derive(Debug, Default)]
pub(super) struct Probe {
    pub uid: String,
    /// The node reached, and how much of its edge.
    node: usize,
    along: usize,
    /// How many of its octets are in the tree.
    depth: usize,
    /// The octet after those, if the UID goes on where the tree does not.
    fork: Option<u8>,
    pub examined: usize,
}

/// Zones by a name, which need not be their own.
#[derive(Debug, Default)]
pub(super) struct Names {
    tree: Uids,
    zones: Vec<(String, Zone)>,
}

impl Texts for [(String, Zone)] {
    fn text(&self, place: usize) -> Option<&str> {
        self.get(place).map(|(name, _)| name.as_str())
    }
}

impl Names {
    pub(super) fn find(&self, name: &str) -> (Probe, Option<&Zone>) {
        let zones = self.zones.as_slice();
        let probe = self.tree.probe_decoded(zones, name);
        let zone = self.tree.row(&probe).and_then(|place| zones.get(place));
        (probe, zone.map(|(_, zone)| zone))
    }
    /// Add one that was not found.
    pub(super) fn add(&mut self, probe: Probe, zone: Zone) {
        self.tree
            .add(self.zones.as_slice(), &probe, self.zones.len());
        self.zones.push((probe.uid, zone));
    }
    pub(super) fn zones(&self) -> impl Iterator<Item = &Zone> {
        self.zones.iter().map(|(_, zone)| zone)
    }
}

impl Uids {
    /// Decode a TEXT value and look it up.
    pub(super) fn probe(&self, texts: &(impl Texts + ?Sized), text: &str) -> Probe {
        self.probe_all(texts, decoded(text), text.len())
    }
    /// Look a decoded text up.
    pub(super) fn probe_decoded(&self, texts: &(impl Texts + ?Sized), text: &str) -> Probe {
        self.probe_all(texts, text.chars(), text.len())
    }
    fn probe_all(
        &self,
        texts: &(impl Texts + ?Sized),
        text: impl Iterator<Item = char>,
        examined: usize,
    ) -> Probe {
        let mut probe = Probe {
            examined,
            ..Probe::default()
        };
        for c in text {
            for &octet in c.encode_utf8(&mut [0; 4]).as_bytes() {
                self.step(texts, &mut probe, octet);
            }
            probe.uid.push(c);
        }
        probe
    }
    fn step(&self, texts: &(impl Texts + ?Sized), probe: &mut Probe, octet: u8) {
        if probe.fork.is_some() {
            return;
        }
        let next = self.nodes.get(probe.node).and_then(|node| {
            if probe.along < node.len {
                probe.examined = probe.examined.saturating_add(1);
                let same = node.octet(texts, probe.along) == Some(octet);
                return same.then_some((probe.node, probe.along.saturating_add(1)));
            }
            Some((node.children.get(octet)?, 1))
        });
        match next {
            Some((node, along)) => {
                (probe.node, probe.along) = (node, along);
                probe.depth = probe.depth.saturating_add(1);
            }
            None => probe.fork = Some(octet),
        }
    }
    /// The row that has this UID.
    pub(super) fn row(&self, probe: &Probe) -> Option<usize> {
        let node = self.nodes.get(probe.node)?;
        let whole = probe.fork.is_none() && probe.along == node.len;
        node.row.filter(|_| whole)
    }
    /// Add a UID that no row has. `texts` does not hold `row` yet.
    pub(super) fn add(&mut self, texts: &(impl Texts + ?Sized), probe: &Probe, row: usize) {
        if self.nodes.is_empty() {
            self.nodes.push(Node::default());
        }
        let next = self.nodes.len();
        let Some(node) = self.nodes.get_mut(probe.node) else {
            return;
        };
        // Leaving an edge in its middle cuts it in two.
        let mut lower = None;
        let inside = probe.along < node.len;
        if let Some(octet) = node.octet(texts, probe.along).filter(|_| inside) {
            lower = Some(Node {
                row: node.row.take(),
                owner: node.owner,
                from: node.from.saturating_add(probe.along),
                len: node.len.saturating_sub(probe.along),
                children: mem::take(&mut node.children),
            });
            node.children.insert(octet, next);
            node.len = probe.along;
        }
        let leaf = next.saturating_add(usize::from(lower.is_some()));
        let mut upper = None;
        match probe.fork {
            None => node.row = Some(row),
            Some(first) => {
                node.children.insert(first, leaf);
                upper = Some(Node {
                    row: Some(row),
                    owner: row,
                    from: probe.depth,
                    len: probe.uid.len().saturating_sub(probe.depth),
                    children: Children::default(),
                });
            }
        }
        self.nodes.extend(lower.into_iter().chain(upper));
    }
}

impl Node {
    fn octet(&self, texts: &(impl Texts + ?Sized), along: usize) -> Option<u8> {
        let text = texts.text(self.owner)?;
        let at = self.from.saturating_add(along);
        text.as_bytes().get(at).copied()
    }
}
