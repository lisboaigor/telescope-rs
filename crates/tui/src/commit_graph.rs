//! The lines of the history: each commit in a lane, joined to its parents by lines that bend
//! with round corners.

/// A character of the lines, with the lane that gives it its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// What is drawn: a commit, a line, a corner or a space.
    pub symbol: char,
    /// The lane it belongs to, from the left.
    pub lane: usize,
}

/// A commit as the lines see it.
#[derive(Debug, Clone, Copy)]
pub struct Node<'a> {
    /// Its name.
    pub hash: &'a str,
    /// The commits it comes from, the first one being the branch it was on.
    pub parents: &'a [String],
}

/// One line of cells for each commit, which must come before its parents.
#[must_use]
pub fn draw(history: &[Node<'_>]) -> Vec<Vec<Cell>> {
    // What each lane is going down to.
    let mut lanes: Vec<Option<&str>> = Vec::new();
    history.iter().map(|node| row(&mut lanes, *node)).collect()
}

fn row<'a>(lanes: &mut Vec<Option<&'a str>>, node: Node<'a>) -> Vec<Cell> {
    let waiting = |lane: &Option<&str>| *lane == Some(node.hash);
    let own = lanes.iter().position(waiting);
    let own = own.unwrap_or_else(|| free(lanes, &[]));
    // The other lanes that were going to this commit end in it.
    let ending: Vec<usize> = (0..lanes.len())
        .filter(|&lane| lane != own && waiting(&lanes[lane]))
        .collect();
    let through: Vec<usize> = (0..lanes.len())
        .filter(|&lane| lane != own && !ending.contains(&lane) && lanes[lane].is_some())
        .collect();
    lanes[own] = node.parents.first().map(String::as_str);
    // Where the node reaches to, and with which corner.
    let mut reached: Vec<(usize, char)> = ending
        .iter()
        .map(|&lane| (lane, if lane > own { '╯' } else { '╰' }))
        .collect();
    for parent in node.parents.iter().skip(1) {
        let there = through
            .iter()
            .find(|&&lane| lanes[lane] == Some(parent.as_str()));
        match there {
            Some(&lane) => reached.push((lane, if lane > own { '┤' } else { '├' })),
            None => {
                // A lane that ends here still has its corner in this line.
                let mut taken = ending.clone();
                taken.push(own);
                let lane = free(lanes, &taken);
                lanes[lane] = Some(parent);
                reached.push((lane, if lane > own { '╮' } else { '╭' }));
            }
        }
    }
    for &lane in &ending {
        lanes[lane] = None;
    }

    let last = reached.iter().map(|&(lane, _)| lane);
    let last = last.chain(through.iter().copied()).fold(own, usize::max);
    let mut cells: Vec<Cell> = (0..=last * 2)
        .map(|at| Cell {
            symbol: ' ',
            lane: at / 2,
        })
        .collect();
    for &lane in &through {
        cells[lane * 2].symbol = '│';
    }
    for &(lane, corner) in &reached {
        cells[lane * 2].symbol = corner;
    }
    // From the farthest, so that the nearer lines give their color to what they share.
    reached.sort_by_key(|&(lane, _)| std::cmp::Reverse(lane.abs_diff(own)));
    for &(lane, _) in &reached {
        let (from, to) = (lane.min(own) * 2, lane.max(own) * 2);
        for cell in &mut cells[from + 1..to] {
            match cell.symbol {
                ' ' | '─' => {
                    *cell = Cell {
                        symbol: '─', lane
                    };
                }
                symbol => cell.symbol = crossed(symbol),
            }
        }
    }
    cells[own * 2].symbol = if node.parents.len() > 1 { '○' } else { '●' };
    while lanes.last() == Some(&None) {
        lanes.pop();
    }
    cells
}

/// The first lane with nothing in it that is not one of `taken`, or a new one.
fn free(lanes: &mut Vec<Option<&str>>, taken: &[usize]) -> usize {
    let free = (0..lanes.len()).find(|lane| lanes[*lane].is_none() && !taken.contains(lane));
    free.unwrap_or_else(|| {
        lanes.push(None);
        lanes.len() - 1
    })
}

/// What a line or a corner becomes when another line goes on past it.
const fn crossed(symbol: char) -> char {
    match symbol {
        '╯' | '╰' => '┴',
        '╮' | '╭' => '┬',
        '│' | '┤' | '├' => '┼',
        symbol => symbol,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws commits written as `name parent parent`.
    fn drawn(history: &[&str]) -> Vec<String> {
        let split: Vec<(&str, Vec<String>)> = history
            .iter()
            .map(|line| {
                let mut words = line.split(' ');
                let hash = words.next().unwrap_or_default();
                (hash, words.map(str::to_owned).collect())
            })
            .collect();
        let nodes: Vec<Node<'_>> = split
            .iter()
            .map(|(hash, parents)| Node { hash, parents })
            .collect();
        let rows = draw(&nodes);
        rows.iter()
            .map(|cells| cells.iter().map(|cell| cell.symbol).collect())
            .collect()
    }

    #[test]
    fn a_line_of_commits_stays_in_one_lane() {
        assert_eq!(drawn(&["c b", "b a", "a"]), ["●", "●", "●"]);
    }

    #[test]
    fn a_merge_opens_a_lane_that_ends_where_the_branch_started() {
        let rows = drawn(&["m a b", "a r", "b r", "r"]);
        assert_eq!(rows, ["○─╮", "● │", "│ ●", "●─╯"]);
    }

    #[test]
    fn a_lane_crosses_the_ones_in_the_way() {
        // `x` and `y` are tips beside the line of `m`, which merges a third branch.
        let rows = drawn(&["x r", "y s", "m r t", "t r", "s r", "r"]);
        assert_eq!(rows[2], "│ │ ○─╮");
        let rows = drawn(&["m a b", "a c d", "b r", "c r", "d r", "r"]);
        assert_eq!(rows[1], "○─┼─╮");
        assert_eq!(rows[5], "●─┴─╯");
    }

    #[test]
    fn a_merge_of_a_lane_already_there_joins_it() {
        let rows = drawn(&["x b", "m a b", "a b", "b"]);
        assert_eq!(rows[1], "├─○");
    }
}
