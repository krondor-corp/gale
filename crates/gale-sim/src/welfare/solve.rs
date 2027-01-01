//! Welfare-max as min-cost flow over the welfare network.

use gale_engine::{EmployerId, Matching};

use super::flow::Network;
use super::{WelfareMax, WelfareObjective};
use crate::metrics::SimError;

impl WelfareObjective {
    /// The feasible matching of highest welfare: every teacher at a school
    /// acceptable to both or unplaced, no school over its seats.
    pub fn solve(&self) -> Result<WelfareMax, SimError> {
        let (teachers, schools) = (self.instance.applicants, self.instance.employers);
        let source = 0;
        let teacher_node = |i: usize| 1 + i;
        let school_node = |j: usize| 1 + teachers + j;
        let sink = 1 + teachers + schools;

        let mut net = Network::new(sink + 1);
        let mut pair_arcs = Vec::with_capacity(teachers);
        for i in 0..teachers {
            net.add_arc(source, teacher_node(i), 1, 0);
            let arcs: Vec<(usize, usize)> = self.acceptable[i]
                .iter()
                .map(|&j| {
                    let cost = self.cost(i, j).expect("costs are checked in new");
                    (j, net.add_arc(teacher_node(i), school_node(j), 1, -cost))
                })
                .collect();
            net.add_arc(teacher_node(i), sink, 1, 0);
            pair_arcs.push(arcs);
        }
        for (j, &seats) in self.instance.capacity.iter().enumerate() {
            net.add_arc(school_node(j), sink, i64::from(seats), 0);
        }
        net.min_cost_max_flow(source, sink);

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
