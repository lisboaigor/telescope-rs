//! Orders the modules in layers, from top to bottom.

use std::collections::BTreeMap;

use crate::model::{Layering, ModuleId, ModuleLink};

/// Number of imports from one node to another.
pub(crate) type Weights = BTreeMap<(usize, usize), u32>;

/// Computes the layers. `uses[m]` are the modules `m` depends on, and `weights` every link between
/// modules.
///
/// Modules in a cycle (a strongly connected component) share a layer. The layer
/// of each group is the **longest** path from a module nobody depends on, so every
/// dependency outside a cycle points down. Within a layer, linked modules are close to
/// each other: see [`arrange`].
#[must_use]
pub(crate) fn layering(uses: &[Vec<usize>], weights: &Weights) -> Layering {
    let (layers, cycles) = order(uses);
    let layers = arrange(layers, weights);
    let modules = |groups: Vec<Vec<usize>>| {
        let ids = |group: Vec<usize>| group.into_iter().map(|id| ModuleId(id as u32)).collect();
        groups.into_iter().map(ids).collect()
    };
    Layering {
        layers: modules(layers),
        cycles: modules(cycles),
        links: weights
            .iter()
            .map(|(&(from, to), &weight)| ModuleLink {
                from: ModuleId(from as u32),
                to: ModuleId(to as u32),
                weight,
            })
            .collect(),
        names: Vec::new(),
    }
}

/// Layers and cycles of any graph. `uses[i]` are the nodes `i` points to.
pub(crate) fn order(uses: &[Vec<usize>]) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let groups = components(uses);

    let mut group_of = vec![0; uses.len()];
    for (group, members) in groups.iter().enumerate() {
        for &module in members {
            group_of[module] = group;
        }
    }

    // Whoever uses a group comes before it, so its depth is already final here.
    let mut depths = vec![0; groups.len()];
    for (group, members) in groups.iter().enumerate() {
        for &used in members.iter().flat_map(|&module| &uses[module]) {
            let used = group_of[used];
            if used != group {
                depths[used] = depths[used].max(depths[group] + 1);
            }
        }
    }

    let height = depths.iter().max().map_or(0, |deepest| deepest + 1);
    let mut layers = vec![Vec::new(); height];
    for (module, &group) in group_of.iter().enumerate() {
        layers[depths[group]].push(module);
    }

    let mut cycles: Vec<Vec<usize>> = groups
        .into_iter()
        .filter(|members| members.len() > 1)
        .collect();
    for cycle in &mut cycles {
        cycle.sort_unstable();
    }
    cycles.sort_unstable();
    (layers, cycles)
}

/// Sweeps of [`arrange`]. More of them rarely change anything.
const SWEEPS: usize = 8;

/// Puts each node close to those it is linked to, without changing its layer. It is computed once
/// for the whole graph, from the links of everybody: whoever draws it does not move anything when
/// the focus changes. The same graph always comes out the same.
///
/// Each sweep moves a node to the average place of its neighbors, and the sweep with the shortest
/// links wins.
pub(crate) fn arrange(layers: Vec<Vec<usize>>, weights: &Weights) -> Vec<Vec<usize>> {
    let mut neighbors: BTreeMap<usize, Vec<(usize, f64)>> = BTreeMap::new();
    for (&(from, to), &weight) in weights {
        // A strong link counts more, but does not silence the others.
        let weight = f64::from(weight).sqrt();
        neighbors.entry(from).or_default().push((to, weight));
        neighbors.entry(to).or_default().push((from, weight));
    }
    // Layers are centered on each other, so the middle of each one is zero.
    let places = |layers: &[Vec<usize>]| -> BTreeMap<usize, f64> {
        let layers = layers.iter().flat_map(|layer| {
            let middle = layer.len().saturating_sub(1) as f64 / 2.0;
            let nodes = layer.iter().enumerate();
            nodes.map(move |(index, &node)| (node, index as f64 - middle))
        });
        layers.collect()
    };
    let length = |layers: &[Vec<usize>]| -> f64 {
        let places = places(layers);
        let linked = neighbors.iter();
        linked
            .flat_map(|(node, others)| others.iter().map(move |other| (node, other)))
            .map(|(node, (other, weight))| (places[node] - places[other]).abs() * weight)
            .sum()
    };

    let mut best = (length(&layers), layers.clone());
    let mut layers = layers;
    for sweep in 0..SWEEPS {
        let mut order: Vec<usize> = (0..layers.len()).collect();
        if sweep % 2 == 1 {
            order.reverse();
        }
        for index in order {
            let places = places(&layers);
            let wanted = |node: usize| {
                let others = neighbors.get(&node)?;
                let total: f64 = others.iter().map(|(_, weight)| weight).sum();
                let sum = others.iter().map(|(other, weight)| places[other] * weight);
                Some(sum.sum::<f64>() / total)
            };
            // Without links, it stays where it is.
            let target = |node: usize| wanted(node).unwrap_or(places[&node]);
            layers[index].sort_by(|&a, &b| target(a).total_cmp(&target(b)));
        }
        let length = length(&layers);
        // Not for a rounding error.
        if length + 1e-6 < best.0 {
            best = (length, layers.clone());
        }
    }
    best.1
}

/// Strongly connected components, by Kosaraju's algorithm. They come out in
/// topological order: a component appears before the ones it uses.
pub(crate) fn components(uses: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut used_by = vec![Vec::new(); uses.len()];
    for (module, targets) in uses.iter().enumerate() {
        for &target in targets {
            used_by[target].push(module);
        }
    }

    let mut visited = vec![false; uses.len()];
    let mut finished = Vec::with_capacity(uses.len());
    for module in 0..uses.len() {
        finished.extend(post_order(uses, module, &mut visited));
    }

    visited.fill(false);
    finished
        .into_iter()
        .rev()
        .map(|module| post_order(&used_by, module, &mut visited))
        .filter(|members| !members.is_empty())
        .collect()
}

/// Nodes reachable from `start` and not visited yet, each one after those it
/// leads to. Empty if `start` was already visited.
fn post_order(edges: &[Vec<usize>], start: usize, visited: &mut [bool]) -> Vec<usize> {
    let mut order = Vec::new();
    if std::mem::replace(&mut visited[start], true) {
        return order;
    }
    let mut path = vec![(start, edges[start].iter())];
    while let Some((node, targets)) = path.last_mut() {
        match targets.next() {
            Some(&target) if !visited[target] => {
                visited[target] = true;
                path.push((target, edges[target].iter()));
            }
            Some(_) => {}
            None => {
                order.push(*node);
                path.pop();
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layering_of(uses: &[&[u32]]) -> (Vec<Vec<u32>>, Vec<Vec<u32>>) {
        let uses: Vec<Vec<_>> = uses
            .iter()
            .map(|targets| targets.iter().map(|&to| to as usize).collect())
            .collect();
        let numbers = |groups: Vec<Vec<ModuleId>>| {
            groups
                .into_iter()
                .map(|group| group.into_iter().map(|id| id.0).collect())
                .collect()
        };
        let Layering { layers, cycles, .. } = layering(&uses, &Weights::new());
        (numbers(layers), numbers(cycles))
    }

    #[test]
    fn the_longest_path_decides_the_layer() {
        // 0 uses 1 and 2; 1 uses 2: 2 goes below 1, not next to it.
        assert_eq!(
            layering_of(&[&[1, 2], &[2], &[]]),
            (vec![vec![0], vec![1], vec![2]], vec![])
        );
    }

    #[test]
    fn a_cycle_shares_a_layer_and_is_reported() {
        // 3 → {0 → 1 → 2 → 0} → 4, and 5 on its own.
        assert_eq!(
            layering_of(&[&[1], &[2], &[0, 4], &[1], &[], &[]]),
            (
                vec![vec![3, 5], vec![0, 1, 2], vec![4]],
                vec![vec![0, 1, 2]]
            )
        );
    }

    #[test]
    fn separate_cycles_stay_separate() {
        assert_eq!(
            layering_of(&[&[1], &[0, 2], &[3], &[2]]),
            (vec![vec![0, 1], vec![2, 3]], vec![vec![0, 1], vec![2, 3]])
        );
    }

    #[test]
    fn linked_nodes_get_close() {
        // The one that uses 3 is on the other side, and 5 has no links.
        let weights = Weights::from([((0, 4), 1), ((1, 3), 9), ((2, 4), 2)]);
        let layers = vec![vec![0, 1, 2], vec![3, 4]];
        let arranged = arrange(layers, &weights);
        assert_eq!(arranged, [vec![1, 0, 2], vec![3, 4]]);
        assert_eq!(arrange(arranged.clone(), &weights), arranged);
        let alone = vec![vec![2, 0], vec![1]];
        assert_eq!(arrange(alone.clone(), &Weights::new()), alone);
    }

    #[test]
    fn no_modules_no_layers() {
        assert_eq!(layering_of(&[]), (vec![], vec![]));
    }
}
