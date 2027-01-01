//! Welfare-max as min-cost flow over the welfare network.

use gale_engine::{EmployerId, Matching};

use super::flow::Network;
use super::objective::cost;
use super::{WelfareMax, WelfareObjective};
use crate::metrics::SimError;

impl WelfareObjective {
    /// The feasible matching of highest welfare: every teacher at a school
    /// acceptable to both or unplaced, no school over its seats.
    pub fn solve(&self) -> Result<WelfareMax, SimError> {
        let (teachers, schools) = (self.instance.applicants, self.instance.employers);
        let teacher_node = |i: usize| i;
        let school_node = |j: usize| teachers + j;
        let sink = teachers + schools;

        let mut net = Network::new(sink + 1);
        let mut pair_arcs = Vec::with_capacity(teachers);
        for (i, row) in self.acceptable.iter().enumerate() {
            let arcs: Vec<(usize, usize)> = row
                .iter()
                .map(|&(j, w)| {
                    let cost = cost(w).expect("costs are checked in new");
                    (j, net.add_arc(teacher_node(i), school_node(j), 1, -cost))
                })
                .collect();
            net.add_arc(teacher_node(i), sink, 1, 0);
            pair_arcs.push(arcs);
        }
        for (j, &seats) in self.instance.capacity.iter().enumerate() {
            net.add_arc(school_node(j), sink, i64::from(seats), 0);
        }
        for i in 0..teachers {
            // The unplaced arc always leads to the sink.
            let routed = net.route(teacher_node(i), sink);
            debug_assert!(routed, "teacher {i} has an unplaced arc");
        }

        let assignments = pair_arcs
            .iter()
            .map(|arcs| {
                arcs.iter()
                    .find(|&&(_, arc)| net.flow(arc) > 0)
                    .map(|&(j, _)| EmployerId::new(j as u32))
            })
            .collect();
        let matching = Matching::from_assignments(&self.instance, assignments)?;
        let welfare = self.welfare(&matching);
        Ok(WelfareMax { matching, welfare })
    }
}
