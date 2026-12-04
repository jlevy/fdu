//! Bounded source dependency projections over qualified Python import witnesses.

use std::collections::BTreeMap;
use std::io;

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ModuleKey<'a> {
    pub(super) name: &'a str,
    pub(super) file_key: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CycleCoverage {
    Qualified,
    Incomplete,
    Unavailable,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CycleLimits {
    pub(super) vertices: usize,
    pub(super) key_bytes: usize,
    pub(super) occurrences: usize,
    /// Counts every source destination and prerequisite, even repeated edges.
    pub(super) edges: usize,
    /// Bounds packed forward/reverse adjacency and iterative traversals in machine words.
    pub(super) traversal_words: usize,
}

#[derive(Serialize)]
pub(super) struct CycleGraph {
    vertices: Vec<Vertex>,
    occurrences: usize,
    edge_witnesses: usize,
    primary: Relation,
    possible: Relation,
}

impl CycleGraph {
    pub(super) fn primary_edge_indices(
        &self,
        from: ModuleKey<'_>,
        to: ModuleKey<'_>,
    ) -> Option<[usize; 2]> {
        let index = |key: ModuleKey<'_>| {
            self.vertices
                .binary_search_by(|vertex| {
                    (vertex.name.as_str(), vertex.file_key.as_str()).cmp(&(key.name, key.file_key))
                })
                .ok()
        };
        let edge = [index(from)?, index(to)?];
        self.primary.edges.binary_search(&edge).ok().map(|_| edge)
    }
}

#[derive(Serialize)]
struct Vertex {
    name: String,
    file_key: String,
    coverage: CycleCoverage,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Relation {
    edges: Vec<[usize; 2]>,
    components: Vec<Component>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Component {
    members: Vec<usize>,
    cyclic: bool,
}

struct VertexState {
    ordinal: usize,
    coverage: Option<CycleCoverage>,
}

pub(super) struct CycleGraphBuilder {
    limits: CycleLimits,
    vertices: BTreeMap<String, BTreeMap<String, VertexState>>,
    vertex_count: usize,
    key_bytes: usize,
    occurrences: usize,
    edge_witnesses: usize,
    failed: bool,
    // The value records whether any witness also belongs to primary.
    edges: BTreeMap<(usize, usize), bool>,
}

fn limited_count(count: usize, add: usize, limit: usize, label: &str) -> io::Result<usize> {
    count.checked_add(add).filter(|total| *total <= limit).ok_or_else(|| {
        io::Error::other(format!("Python import cycle {label} exceeds limit {limit}"))
    })
}

impl CycleGraphBuilder {
    pub(super) fn new(limits: CycleLimits) -> Self {
        Self {
            limits,
            vertices: BTreeMap::new(),
            vertex_count: 0,
            key_bytes: 0,
            occurrences: 0,
            edge_witnesses: 0,
            failed: false,
            edges: BTreeMap::new(),
        }
    }

    fn require_valid(&self) -> io::Result<()> {
        if self.failed {
            return Err(io::Error::other("cannot use incomplete Python import cycle graph"));
        }
        Ok(())
    }

    fn get(&self, key: ModuleKey<'_>) -> Option<&VertexState> {
        self.vertices.get(key.name)?.get(key.file_key)
    }

    fn intern(&mut self, key: ModuleKey<'_>) -> io::Result<usize> {
        if let Some(state) = self.get(key) {
            return Ok(state.ordinal);
        }
        if key.name.is_empty() || key.file_key.is_empty() {
            return Err(io::Error::other("empty Python import cycle module name or file key"));
        }
        let ordinal = self.vertex_count;
        let vertex_count = limited_count(ordinal, 1, self.limits.vertices, "vertices")?;
        let bytes =
            limited_count(self.key_bytes, key.name.len(), self.limits.key_bytes, "key bytes")?;
        let key_bytes =
            limited_count(bytes, key.file_key.len(), self.limits.key_bytes, "key bytes")?;
        self.vertices
            .entry(key.name.to_owned())
            .or_default()
            .insert(key.file_key.to_owned(), VertexState { ordinal, coverage: None });
        self.vertex_count = vertex_count;
        self.key_bytes = key_bytes;
        Ok(ordinal)
    }

    // An importer can already exist as a destination. A destination-only vertex
    // has unavailable coverage, even when the same file has a different importer name.
    pub(super) fn add_importer(
        &mut self,
        key: ModuleKey<'_>,
        coverage: CycleCoverage,
    ) -> io::Result<()> {
        self.require_valid()?;
        self.failed = true;
        if self.get(key).is_some_and(|state| state.coverage.is_some()) {
            return Err(io::Error::other("duplicate Python import cycle importer"));
        }
        self.intern(key)?;
        let state = self
            .vertices
            .get_mut(key.name)
            .and_then(|files| files.get_mut(key.file_key))
            .expect("interned importer");
        state.coverage = Some(coverage);
        self.failed = false;
        Ok(())
    }

    /// Retain the occurrence count even for unqualified importers, unresolved
    /// destinations, and repeated edges. Pass only source-backed destinations
    /// and prerequisites that are not already introduced ancestors.
    pub(super) fn add_lookup<'a>(
        &mut self,
        from: Option<ModuleKey<'a>>,
        possible_member: bool,
        destination: Option<ModuleKey<'a>>,
        prerequisites: impl IntoIterator<Item = ModuleKey<'a>>,
    ) -> io::Result<()> {
        self.require_valid()?;
        self.failed = true;
        self.occurrences =
            limited_count(self.occurrences, 1, self.limits.occurrences, "occurrences")?;
        if let Some(from) = from {
            let from = self
                .get(from)
                .filter(|state| {
                    matches!(
                        state.coverage,
                        Some(CycleCoverage::Qualified | CycleCoverage::Incomplete)
                    )
                })
                .ok_or_else(|| io::Error::other("unqualified Python import cycle importer"))?
                .ordinal;
            for key in destination.into_iter().chain(prerequisites) {
                self.edge_witnesses =
                    limited_count(self.edge_witnesses, 1, self.limits.edges, "edge witnesses")?;
                let to = self.intern(key)?;
                *self.edges.entry((from, to)).or_default() |= !possible_member;
            }
        }
        self.failed = false;
        Ok(())
    }

    pub(super) fn finish(self) -> io::Result<CycleGraph> {
        self.require_valid()?;
        let vertices = self.vertex_count;
        let edges = self.edges.len();
        if vertices > 0 {
            // Two offset tables (V+1 each), two edge tables (E each), and up to
            // four words per vertex in DFS marks, stack and finish order.
            let words = vertices
                .checked_mul(6)
                .and_then(|vertex_words| edges.checked_mul(2)?.checked_add(vertex_words))
                .and_then(|words| words.checked_add(2));
            if words.is_none_or(|words| words > self.limits.traversal_words) {
                return Err(io::Error::other(format!(
                    "Python import cycle traversal workspace exceeds word limit {}",
                    self.limits.traversal_words
                )));
            }
        }
        let mut registry = Vec::with_capacity(vertices);
        let mut remap = vec![0; vertices];
        for (name, files) in self.vertices {
            for (file_key, state) in files {
                remap[state.ordinal] = registry.len();
                registry.push(Vertex {
                    name: name.clone(),
                    file_key,
                    coverage: state.coverage.unwrap_or(CycleCoverage::Unavailable),
                });
            }
        }
        let mut primary = Vec::new();
        let mut possible = Vec::with_capacity(edges);
        for ((from, to), is_primary) in self.edges {
            let edge = [remap[from], remap[to]];
            if is_primary {
                primary.push(edge);
            }
            possible.push(edge);
        }
        drop(remap);
        Ok(CycleGraph {
            vertices: registry,
            occurrences: self.occurrences,
            edge_witnesses: self.edge_witnesses,
            primary: Relation::new(vertices, primary),
            possible: Relation::new(vertices, possible),
        })
    }
}

struct Adjacency {
    offsets: Vec<usize>,
    targets: Vec<usize>,
}

impl Adjacency {
    fn new(vertex_count: usize, edges: &[[usize; 2]], reverse: bool) -> Self {
        let [from, to] = if reverse { [1, 0] } else { [0, 1] };
        let mut offsets = vec![0; vertex_count + 1];
        for edge in edges {
            offsets[edge[from] + 1] += 1;
        }
        for index in 0..vertex_count {
            offsets[index + 1] += offsets[index];
        }
        let mut next = offsets[..vertex_count].to_vec();
        let mut targets = vec![0; edges.len()];
        for edge in edges {
            let owner = edge[from];
            targets[next[owner]] = edge[to];
            next[owner] += 1;
        }
        Self { offsets, targets }
    }

    fn neighbors(&self, vertex: usize) -> &[usize] {
        &self.targets[self.offsets[vertex]..self.offsets[vertex + 1]]
    }

    fn finish_order(&self, vertex_count: usize) -> Vec<usize> {
        let mut seen = vec![false; vertex_count];
        let mut stack = Vec::with_capacity(vertex_count);
        let mut order = Vec::with_capacity(vertex_count);
        for start in 0..vertex_count {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            stack.push((start, 0));
            while let Some((vertex, neighbor_index)) = stack.last_mut() {
                if let Some(&neighbor) = self.neighbors(*vertex).get(*neighbor_index) {
                    *neighbor_index += 1;
                    if !std::mem::replace(&mut seen[neighbor], true) {
                        stack.push((neighbor, 0));
                    }
                } else {
                    order.push(*vertex);
                    stack.pop();
                }
            }
        }
        order
    }
}

impl Relation {
    fn new(vertex_count: usize, mut edges: Vec<[usize; 2]>) -> Self {
        edges.sort_unstable();
        if vertex_count == 0 {
            return Self { edges, components: Vec::new() };
        }
        // Visit reversed edges in descending forward finish order to recover SCCs.
        let order = Adjacency::new(vertex_count, &edges, false).finish_order(vertex_count);
        let reverse = Adjacency::new(vertex_count, &edges, true);
        let mut assigned = vec![false; vertex_count];
        let mut stack = Vec::with_capacity(vertex_count);
        let mut components = Vec::new();
        for start in order.into_iter().rev() {
            if std::mem::replace(&mut assigned[start], true) {
                continue;
            }
            stack.push(start);
            let mut members = Vec::new();
            while let Some(vertex) = stack.pop() {
                members.push(vertex);
                for &neighbor in reverse.neighbors(vertex) {
                    if !std::mem::replace(&mut assigned[neighbor], true) {
                        stack.push(neighbor);
                    }
                }
            }
            members.sort_unstable();
            let cyclic = members.len() > 1 || edges.binary_search(&[start, start]).is_ok();
            components.push(Component { members, cyclic });
        }
        components.sort_unstable_by(|left, right| left.members.cmp(&right.members));
        Self { edges, components }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: CycleLimits = CycleLimits {
        vertices: 16,
        key_bytes: 1024,
        occurrences: 128,
        edges: 128,
        traversal_words: 1024,
    };

    fn key(name: &str) -> ModuleKey<'_> {
        ModuleKey { name, file_key: name }
    }

    fn lookup(
        graph: &mut CycleGraphBuilder,
        from: &str,
        to: &str,
        conditional: bool,
    ) -> io::Result<()> {
        graph.add_lookup(Some(key(from)), conditional, Some(key(to)), [])
    }

    #[test]
    fn complete_components_match_independent_reachability() {
        let nodes = 5;
        // Exhaust all directed graphs on the first three vertices, including
        // self-loops. The remaining vertices exercise singleton reporting.
        for bits in 0_u32..1 << 9 {
            let edges: Vec<_> = (0..9)
                .filter(|position| bits & (1 << position) != 0)
                .map(|position| [position / 3, position % 3])
                .collect();
            let mut reachable = [[false; 5]; 5];
            for &[from, to] in &edges {
                reachable[from][to] = true;
            }
            for via in 0..nodes {
                let destinations = reachable[via];
                for row in &mut reachable {
                    if row[via] {
                        for (reachable, through_via) in row.iter_mut().zip(destinations) {
                            *reachable |= through_via;
                        }
                    }
                }
            }
            let expected: Vec<_> = (0..nodes)
                .filter_map(|first| {
                    let members: Vec<_> = (0..nodes)
                        .filter(|&other| {
                            first == other || (reachable[first][other] && reachable[other][first])
                        })
                        .collect();
                    (first == members[0])
                        .then_some(Component { members, cyclic: reachable[first][first] })
                })
                .collect();
            assert_eq!(Relation::new(nodes, edges).components, expected, "graph mask {bits}");
        }
    }

    #[test]
    fn projects_member_back_edges_without_borrowing_alternate_coverage() -> io::Result<()> {
        let mut graph = CycleGraphBuilder::new(LIMITS);
        let package = ModuleKey { name: "package", file_key: "init" };
        let alternate = ModuleKey { name: "package.__init__", file_key: "init" };
        graph.add_importer(key("b"), CycleCoverage::Incomplete)?;
        graph.add_importer(key("a"), CycleCoverage::Qualified)?;
        graph.add_importer(package, CycleCoverage::Qualified)?;
        lookup(&mut graph, "a", "b", false)?;
        lookup(&mut graph, "a", "b", true)?;
        lookup(&mut graph, "b", "a", true)?;
        graph.add_lookup(Some(key("b")), true, Some(alternate), [package])?;
        graph.add_lookup(Some(package), false, Some(package), [])?;
        graph.add_lookup(Some(key("b")), false, None, [package])?;
        graph.add_lookup(None, false, Some(key("unqualified_target")), [])?;

        let graph = graph.finish()?;
        assert_eq!(graph.occurrences, 7);
        assert_eq!(graph.edge_witnesses, 7);
        assert_eq!(
            graph
                .vertices
                .iter()
                .map(|vertex| (vertex.name.as_str(), vertex.coverage))
                .collect::<Vec<_>>(),
            [
                ("a", CycleCoverage::Qualified),
                ("b", CycleCoverage::Incomplete),
                ("package", CycleCoverage::Qualified),
                ("package.__init__", CycleCoverage::Unavailable),
            ]
        );
        assert_eq!(graph.vertices[2].file_key, graph.vertices[3].file_key);
        assert_eq!(graph.primary.edges, [[0, 1], [1, 2], [2, 2]]);
        assert_eq!(graph.possible.edges, [[0, 1], [1, 0], [1, 2], [1, 3], [2, 2]]);
        assert_eq!(
            graph.primary.components,
            [
                Component { members: vec![0], cyclic: false },
                Component { members: vec![1], cyclic: false },
                Component { members: vec![2], cyclic: true },
                Component { members: vec![3], cyclic: false },
            ]
        );
        assert_eq!(
            graph.possible.components,
            [
                Component { members: vec![0, 1], cyclic: true },
                Component { members: vec![2], cyclic: true },
                Component { members: vec![3], cyclic: false },
            ]
        );
        Ok(())
    }

    #[test]
    fn reports_every_vertex_for_an_acyclic_diamond() {
        let relation = Relation::new(4, vec![[0, 2], [0, 1], [2, 3], [1, 3]]);
        assert_eq!(relation.edges, [[0, 1], [0, 2], [1, 3], [2, 3]]);
        assert_eq!(
            relation.components,
            (0..4)
                .map(|vertex| Component { members: vec![vertex], cyclic: false })
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn projects_member_initializers_only_in_possible_graph() -> io::Result<()> {
        let mut graph = CycleGraphBuilder::new(LIMITS);
        graph.add_importer(key("a"), CycleCoverage::Qualified)?;
        graph.add_importer(key("b"), CycleCoverage::Qualified)?;
        graph.add_lookup(Some(key("a")), true, None, [key("b")])?;
        lookup(&mut graph, "b", "a", false)?;
        let graph = graph.finish()?;
        assert_eq!(graph.primary.edges, [[1, 0]]);
        assert_eq!(graph.possible.edges, [[0, 1], [1, 0]]);
        assert_eq!(graph.possible.components, [Component { members: vec![0, 1], cyclic: true }]);
        Ok(())
    }

    #[test]
    fn traverses_a_deep_single_component_iteratively() {
        let vertices = 20_000;
        let edges = (0..vertices).map(|from| [from, (from + 1) % vertices]).collect();
        let relation = Relation::new(vertices, edges);
        assert_eq!(
            relation.components,
            vec![Component { members: (0..vertices).collect(), cyclic: true }]
        );
    }

    #[test]
    fn admits_exact_caps_and_refuses_one_over_each() {
        let exact = CycleLimits {
            vertices: 2,
            key_bytes: 4,
            occurrences: 2,
            edges: 2,
            traversal_words: 18,
        };
        let build = |limits| {
            let mut graph = CycleGraphBuilder::new(limits);
            graph.add_importer(key("a"), CycleCoverage::Qualified)?;
            lookup(&mut graph, "a", "b", false)?;
            lookup(&mut graph, "a", "a", true)?;
            graph.finish()
        };
        assert!(build(exact).is_ok());
        for (limits, label) in [
            (CycleLimits { vertices: 1, ..exact }, "vertices"),
            (CycleLimits { key_bytes: 3, ..exact }, "key bytes"),
            (CycleLimits { occurrences: 1, ..exact }, "occurrences"),
            (CycleLimits { edges: 1, ..exact }, "edge witnesses"),
            (CycleLimits { traversal_words: 17, ..exact }, "traversal workspace"),
        ] {
            let message = build(limits).err().expect("one over must refuse").to_string();
            assert!(message.contains(label), "unexpected error: {message}");
        }
    }

    #[test]
    fn repeat_witnesses_and_unqualified_rows_cannot_bypass_caps() -> io::Result<()> {
        let mut graph = CycleGraphBuilder::new(CycleLimits { edges: 1, ..LIMITS });
        graph.add_importer(key("a"), CycleCoverage::Qualified)?;
        lookup(&mut graph, "a", "a", true)?;
        assert!(lookup(&mut graph, "a", "a", false).is_err());
        assert!(graph.finish().is_err());
        let mut graph = CycleGraphBuilder::new(CycleLimits { occurrences: 0, ..LIMITS });
        assert!(graph.add_lookup(None, false, None, []).is_err());
        Ok(())
    }
}
