//! The order in which the lines of a page are read.

use crate::geometry::Bounds;

fn overlaps_across(a: &Bounds, b: &Bounds) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w
}

fn middle(b: &Bounds) -> f64 {
    b.y + b.h / 2.0
}

/// The places of the lines in the order of reading, by the two rules of Breuel, "High Performance
/// Document Layout Analysis" (2003): a line comes before one below it that it shares a column with,
/// and before one to the right of it unless a line between their heights reaches over both columns.
pub(super) fn reading_order(lines: &[Bounds]) -> Vec<usize> {
    let comes_before = |a: usize, b: usize| {
        let (first, second) = (&lines[a], &lines[b]);
        if overlaps_across(first, second) {
            return middle(first) < middle(second);
        }
        let (top, bottom) = match middle(first) < middle(second) {
            true => (middle(first), middle(second)),
            false => (middle(second), middle(first)),
        };
        first.x < second.x
            && !lines.iter().enumerate().any(|(i, line)| {
                i != a
                    && i != b
                    && (top..=bottom).contains(&middle(line))
                    && overlaps_across(line, first)
                    && overlaps_across(line, second)
            })
    };
    let count = lines.len();
    let after: Vec<Vec<usize>> = (0..count)
        .map(|a| {
            (0..count)
                .filter(|b| a != *b && comes_before(a, *b))
                .collect()
        })
        .collect();
    let mut waits_for = vec![0; count];
    for line in after.iter().flatten() {
        waits_for[*line] += 1;
    }
    let mut left: Vec<usize> = (0..count).collect();
    left.sort_by(|a, b| middle(&lines[*a]).total_cmp(&middle(&lines[*b])));
    let mut order = Vec::with_capacity(count);
    while !left.is_empty() {
        // The rules can contradict each other on a page that is laid out freely. The topmost of the
        // lines that wait for the fewest goes on then.
        let next = (0..left.len())
            .min_by_key(|at| waits_for[left[*at]])
            .unwrap_or(0);
        let line = left.remove(next);
        for b in &after[line] {
            waits_for[*b] -= 1;
        }
        order.push(line);
    }
    order
}
