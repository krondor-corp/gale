//! Min-cost flow by shortest augmenting paths, one supply node at a time,
//! on integer costs.
//!
//! This is the Hungarian algorithm's scheme on a general network: flow
//! enters at one new node at a time and is routed along a shortest path to
//! the sink in the residual network. Each step keeps the flow of minimum
//! cost for the nodes routed so far, so after the last one it is optimal.
//!
//! Dijkstra runs on reduced costs `c(u, v) + pi(u) - pi(v)`, which stay
//! non-negative: a node's potential is set when it is first routed from
//! (high enough that its own arcs have non-negative reduced cost), and after
//! each search only the nodes it settled move, each by its distance minus
//! the sink's. So a search stops as soon as it settles the sink, and its
//! cost is in the nodes it touched, not the size of the network.
//!
//! Everything is deterministic: arcs are scanned in the order they were
//! added, Dijkstra pops the lowest `(distance, node)` first, and a label only
//! changes on a strict improvement, so equal-cost paths always resolve the
//! same way.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// An arc with its residual twin at `index ^ 1`.
#[derive(Debug, Clone)]
struct Arc {
    to: usize,
    cap: i64,
    cost: i64,
}

/// A flow network with integer capacities and costs, and the potentials
/// and scratch space of its searches.
#[derive(Debug, Clone)]
pub(super) struct Network {
    arcs: Vec<Arc>,
    /// Arcs added from each node, in insertion order.
    out: Vec<Vec<usize>>,
    /// Residual twins leaving each node that have capacity (the arc they
    /// undo carries flow), in the order they gained it. Kept apart so a
    /// school scans only the teachers it holds, not every teacher that
    /// lists it.
    undo: Vec<Vec<usize>>,
    potential: Vec<i64>,
    /// Per node: tentative distance of the current search, the arc that
    /// reached it, and whether it is settled. Reset through `touched`.
    dist: Vec<Option<i64>>,
    prev: Vec<usize>,
    settled: Vec<bool>,
    touched: Vec<usize>,
}

impl Network {
    /// A network of `nodes` nodes, no arcs and zero potentials.
    pub(super) fn new(nodes: usize) -> Self {
        Self {
            arcs: Vec::new(),
            out: vec![Vec::new(); nodes],
            undo: vec![Vec::new(); nodes],
            potential: vec![0; nodes],
            dist: vec![None; nodes],
            prev: vec![usize::MAX; nodes],
            settled: vec![false; nodes],
            touched: Vec::new(),
        }
    }

    /* Getters */

    /// Units of flow on arc `arc` (an index returned by [`Network::add_arc`]).
    pub(super) fn flow(&self, arc: usize) -> i64 {
        self.arcs[arc ^ 1].cap
    }

    /* Setters */

    /// Adds an arc `from -> to` and returns its index.
    ///
    /// Arcs into a node that has already been routed from, or costs that
    /// make a negative cycle, break the reduced-cost invariant: add every
    /// arc before the first [`Network::route`] (the welfare network is
    /// acyclic).
    pub(super) fn add_arc(&mut self, from: usize, to: usize, cap: i64, cost: i64) -> usize {
        let index = self.arcs.len();
        self.arcs.push(Arc { to, cap, cost });
        self.arcs.push(Arc {
            to: from,
            cap: 0,
            cost: -cost,
        });
        self.out[from].push(index);
        index
    }

    /// Routes one unit from `from`, a node nothing flows into, to `sink`
    /// along a shortest residual path. Returns `false` if none exists.
    ///
    /// Every node but `from` must have potential from earlier routes (or
    /// zero, if no route has reached it), and `sink` must be reachable only
    /// through nodes whose arcs all start at zero flow or came from earlier
    /// routes — which holds when each supply node is routed once.
    pub(super) fn route(&mut self, from: usize, sink: usize) -> bool {
        // Start `from` high enough that each of its arcs has a non-negative
        // reduced cost; nothing flows into it, so no other arc constrains it.
        self.potential[from] = self.out[from]
            .iter()
            .map(|&a| &self.arcs[a])
            .filter(|arc| arc.cap > 0)
            .map(|arc| self.potential[arc.to] - arc.cost)
            .max()
            .unwrap_or(0);

        let Some(to_sink) = self.dijkstra(from, sink) else {
            self.reset();
            return false;
        };

        let mut v = sink;
        while v != from {
            let arc = self.prev[v];
            let tail = self.arcs[arc ^ 1].to;
            self.push_unit(arc, tail);
            v = tail;
        }

        // Settled nodes move by their distance minus the sink's; the rest
        // stay. Every residual reduced cost stays non-negative.
        for &v in &self.touched {
            if self.settled[v] {
                let d = self.dist[v].expect("a settled node has a distance");
                self.potential[v] += d - to_sink;
            }
        }
        self.reset();
        true
    }

    /// Reduced-cost Dijkstra from `from` over arcs with capacity, stopping
    /// when `sink` is settled. Returns the sink's distance, if reached.
    fn dijkstra(&mut self, from: usize, sink: usize) -> Option<i64> {
        let mut heap = BinaryHeap::new();
        self.dist[from] = Some(0);
        self.touched.push(from);
        heap.push(Reverse((0i64, from)));
        while let Some(Reverse((du, u))) = heap.pop() {
            if self.settled[u] {
                continue;
            }
            self.settled[u] = true;
            if u == sink {
                return Some(du);
            }
            for &a in self.out[u].iter().chain(&self.undo[u]) {
                let arc = &self.arcs[a];
                if arc.cap <= 0 || self.settled[arc.to] {
                    continue;
                }
                let next = du + arc.cost + self.potential[u] - self.potential[arc.to];
                match self.dist[arc.to] {
                    Some(d) if next >= d => {}
                    seen => {
                        if seen.is_none() {
                            self.touched.push(arc.to);
                        }
                        self.dist[arc.to] = Some(next);
                        self.prev[arc.to] = a;
                        heap.push(Reverse((next, arc.to)));
                    }
                }
            }
        }
        None
    }

    /// Moves one unit along `arc` (leaving `tail`), keeping `undo` in step.
    fn push_unit(&mut self, arc: usize, tail: usize) {
        self.arcs[arc].cap -= 1;
        self.arcs[arc ^ 1].cap += 1;
        let head = self.arcs[arc].to;
        if arc % 2 == 1 && self.arcs[arc].cap == 0 {
            // A twin used up: the flow it undid is gone.
            self.undo[tail].retain(|&a| a != arc);
        }
        if arc % 2 == 0 && self.arcs[arc ^ 1].cap == 1 {
            // A forward arc's first unit: its twin can now undo it.
            self.undo[head].push(arc ^ 1);
        }
    }

    /// Clears the scratch state of the last search.
    fn reset(&mut self) {
        for v in self.touched.drain(..) {
            self.dist[v] = None;
            self.prev[v] = usize::MAX;
            self.settled[v] = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_supplies_take_the_two_cheapest_of_three_parallel_routes() {
        // Supplies 0 and 1 each reach the sink 5 through middles 2, 3, 4
        // (costs -5, -3, -4 from supply 0; only -3 from supply 1), one unit
        // per middle. Supply 0 takes the cheapest; supply 1 takes what is left.
        let mut net = Network::new(6);
        let routes: Vec<usize> = [(2, -5), (3, -3), (4, -4)]
            .iter()
            .map(|&(mid, cost)| {
                let arc = net.add_arc(0, mid, 1, cost);
                net.add_arc(mid, 5, 1, 0);
                arc
            })
            .collect();
        let from_one = net.add_arc(1, 3, 1, -3);

        assert!(net.route(0, 5));
        assert!(net.route(1, 5));
        let flows: Vec<i64> = routes.iter().map(|&a| net.flow(a)).collect();
        assert_eq!(flows, vec![1, 0, 0]);
        assert_eq!(net.flow(from_one), 1);
    }

    #[test]
    fn a_later_path_reroutes_earlier_flow_through_a_residual_arc() {
        // Teachers 0, 1; seats 2, 3; sink 4. Teacher 0 is worth 10 at seat 2
        // and 9 at seat 3; teacher 1 only fits seat 2, worth 8. Teacher 0
        // first takes seat 2; routing teacher 1 moves 0 to seat 3 so 1 can
        // take seat 2 (17 in all, not 10).
        let mut net = Network::new(5);
        let zero_two = net.add_arc(0, 2, 1, -10);
        let zero_three = net.add_arc(0, 3, 1, -9);
        let one_two = net.add_arc(1, 2, 1, -8);
        net.add_arc(2, 4, 1, 0);
        net.add_arc(3, 4, 1, 0);

        assert!(net.route(0, 4));
        assert_eq!(net.flow(zero_two), 1);
        assert!(net.route(1, 4));
        assert_eq!(
            (net.flow(zero_two), net.flow(zero_three), net.flow(one_two)),
            (0, 1, 1)
        );
    }

    #[test]
    fn a_supply_with_no_way_to_the_sink_is_not_routed() {
        let mut net = Network::new(3);
        net.add_arc(0, 2, 0, -1);
        assert!(!net.route(0, 2));
        assert!(!net.route(1, 2));
    }
}
