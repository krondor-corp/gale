//! Min-cost flow by successive shortest paths, on integer costs.
//!
//! Dijkstra runs on reduced costs `c(u, v) + pi(u) - pi(v)` (Johnson
//! potentials), which stay non-negative after every augmentation. The
//! starting potentials come from Bellman–Ford, because the welfare network
//! has negative arc costs.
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

/// Reduced-cost shortest paths from the source.
struct Paths {
    /// Each node's distance, if reached.
    dist: Vec<Option<i64>>,
    /// The arc each reached node was reached by.
    prev: Vec<Option<usize>>,
}

/// A flow network with integer capacities and costs.
#[derive(Debug, Clone)]
pub(super) struct Network {
    arcs: Vec<Arc>,
    /// Arc indices leaving each node, in insertion order.
    out: Vec<Vec<usize>>,
}

impl Network {
    /// A network of `nodes` nodes and no arcs.
    pub(super) fn new(nodes: usize) -> Self {
        Self {
            arcs: Vec::new(),
            out: vec![Vec::new(); nodes],
        }
    }

    /* Getters */

    /// Units of flow on arc `arc` (an index returned by [`Network::add_arc`]).
    pub(super) fn flow(&self, arc: usize) -> i64 {
        self.arcs[arc ^ 1].cap
    }

    /* Setters */

    /// Adds an arc `from -> to` and returns its index.
    pub(super) fn add_arc(&mut self, from: usize, to: usize, cap: i64, cost: i64) -> usize {
        let index = self.arcs.len();
        self.arcs.push(Arc { to, cap, cost });
        self.arcs.push(Arc {
            to: from,
            cap: 0,
            cost: -cost,
        });
        self.out[from].push(index);
        self.out[to].push(index + 1);
        index
    }

    /// Sends as much flow from `source` to `sink` as the network allows, at
    /// minimum total cost, one shortest path at a time. Returns the cost.
    ///
    /// The network must have no negative-cost cycle (the welfare network is
    /// acyclic).
    pub(super) fn min_cost_max_flow(&mut self, source: usize, sink: usize) -> i64 {
        let mut potential = self.bellman_ford(source);
        let mut total = 0;
        loop {
            let Paths { dist, prev } = self.dijkstra(source, &potential);
            let Some(to_sink) = dist[sink] else { break };

            // Bottleneck along the path, then push it.
            let mut push = i64::MAX;
            let mut v = sink;
            while v != source {
                let arc = prev[v].expect("a reached node has a predecessor arc");
                push = push.min(self.arcs[arc].cap);
                v = self.arcs[arc ^ 1].to;
            }
            let mut v = sink;
            while v != source {
                let arc = prev[v].expect("a reached node has a predecessor arc");
                self.arcs[arc].cap -= push;
                self.arcs[arc ^ 1].cap += push;
                total += push * self.arcs[arc].cost;
                v = self.arcs[arc ^ 1].to;
            }

            // Every node moves by its distance capped at the sink's
            // (unreached ones by the sink's), which keeps every residual
            // reduced cost non-negative.
            for (p, d) in potential.iter_mut().zip(&dist) {
                *p += d.map_or(to_sink, |d| d.min(to_sink));
            }
        }
        total
    }

    /// Shortest distances from `source` over arcs with capacity, or 0 for
    /// nodes it does not reach (they carry no flow yet, so any value works).
    fn bellman_ford(&self, source: usize) -> Vec<i64> {
        let mut dist: Vec<Option<i64>> = vec![None; self.out.len()];
        dist[source] = Some(0);
        for _ in 0..self.out.len() {
            let mut changed = false;
            for u in 0..self.out.len() {
                let Some(du) = dist[u] else { continue };
                for &a in &self.out[u] {
                    let arc = &self.arcs[a];
                    if arc.cap > 0 && dist[arc.to].is_none_or(|d| du + arc.cost < d) {
                        dist[arc.to] = Some(du + arc.cost);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        dist.into_iter().map(|d| d.unwrap_or(0)).collect()
    }

    /// Reduced-cost shortest paths from `source` over arcs with capacity.
    fn dijkstra(&self, source: usize, potential: &[i64]) -> Paths {
        let n = self.out.len();
        let mut dist: Vec<Option<i64>> = vec![None; n];
        let mut prev: Vec<Option<usize>> = vec![None; n];
        let mut done = vec![false; n];
        let mut heap = BinaryHeap::new();
        dist[source] = Some(0);
        heap.push(Reverse((0i64, source)));
        while let Some(Reverse((du, u))) = heap.pop() {
            if done[u] {
                continue;
            }
            done[u] = true;
            for &a in &self.out[u] {
                let arc = &self.arcs[a];
                if arc.cap <= 0 || done[arc.to] {
                    continue;
                }
                let next = du + arc.cost + potential[u] - potential[arc.to];
                if dist[arc.to].is_none_or(|d| next < d) {
                    dist[arc.to] = Some(next);
                    prev[arc.to] = Some(a);
                    heap.push(Reverse((next, arc.to)));
                }
            }
        }
        Paths { dist, prev }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_units_take_the_two_cheapest_of_three_parallel_routes() {
        // source 0 -> {1, 2, 3} -> sink 4, costs -5, -3, -4, at most 2 units.
        let mut net = Network::new(6);
        net.add_arc(5, 0, 2, 0);
        let routes: Vec<usize> = [(1, -5), (2, -3), (3, -4)]
            .iter()
            .map(|&(mid, cost)| {
                let arc = net.add_arc(0, mid, 1, cost);
                net.add_arc(mid, 4, 1, 0);
                arc
            })
            .collect();

        assert_eq!(net.min_cost_max_flow(5, 4), -9);
        let flows: Vec<i64> = routes.iter().map(|&a| net.flow(a)).collect();
        assert_eq!(flows, vec![1, 0, 1]);
    }

    #[test]
    fn a_later_path_reroutes_earlier_flow_through_a_residual_arc() {
        // Teachers 1, 2; seats 3, 4. Teacher 1 is worth 10 at seat 3 and 9 at
        // seat 4; teacher 2 only fits seat 3, worth 8. Greedy puts 1 at 3;
        // the optimum (17) moves 1 to 4 so 2 can take 3.
        let mut net = Network::new(6);
        net.add_arc(0, 1, 1, 0);
        net.add_arc(0, 2, 1, 0);
        let one_three = net.add_arc(1, 3, 1, -10);
        let one_four = net.add_arc(1, 4, 1, -9);
        let two_three = net.add_arc(2, 3, 1, -8);
        net.add_arc(3, 5, 1, 0);
        net.add_arc(4, 5, 1, 0);

        assert_eq!(net.min_cost_max_flow(0, 5), -17);
        assert_eq!(
            (net.flow(one_three), net.flow(one_four), net.flow(two_three)),
            (0, 1, 1)
        );
    }
}
