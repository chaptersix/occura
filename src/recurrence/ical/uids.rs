//! Which UIDs were seen before, in time linear in their octets.
//!
//! A tree over the decoded UIDs of one calendar object and type. Each edge is
//! a part of the UID of a row, so nothing is stored twice. Looking a UID up
//! reads each of its octets once and compares it with at most one other. A
//! sorted map would compare a long common beginning again at every step, and a
//! hash of a fixed function can be made to collide.
use super::Row;
use alloc::{string::String, vec::Vec};
use core::mem;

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

impl Uids {
    /// Decode a TEXT value and look it up.
    pub(super) fn probe(&self, rows: &[Row<'_>], text: &str) -> Probe {
        let mut probe = Probe {
            examined: text.len(),
            ..Probe::default()
        };
        let mut rest = text.chars().peekable();
        while let Some(c) = rest.next() {
            let decoded = match rest.peek() {
                Some('n' | 'N') if c == '\\' => Some('\n'),
                Some(&c2 @ ('\\' | ';' | ',')) if c == '\\' => Some(c2),
                _ => None,
            };
            if decoded.is_some() {
                rest.next();
            }
            let c = decoded.unwrap_or(c);
            for &octet in c.encode_utf8(&mut [0; 4]).as_bytes() {
                self.step(rows, &mut probe, octet);
            }
            probe.uid.push(c);
        }
        probe
    }
    fn step(&self, rows: &[Row<'_>], probe: &mut Probe, octet: u8) {
        if probe.fork.is_some() {
            return;
        }
        let next = self.nodes.get(probe.node).and_then(|node| {
            if probe.along < node.len {
                probe.examined = probe.examined.saturating_add(1);
                let same = node.octet(rows, probe.along) == Some(octet);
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
    /// Add a UID that no row has. `rows` does not hold `row` yet.
    pub(super) fn add(&mut self, rows: &[Row<'_>], probe: &Probe, row: usize) {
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
        if let Some(octet) = node.octet(rows, probe.along).filter(|_| inside) {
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
    fn octet(&self, rows: &[Row<'_>], along: usize) -> Option<u8> {
        let uid = rows.get(self.owner)?.uid.as_ref()?;
        let at = self.from.saturating_add(along);
        uid.as_bytes().get(at).copied()
    }
}
