// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// binary-trees N: build and count complete binary trees, one node an allocation: a stretch tree of depth N + 1,
// one tree of depth N kept to the end, and for each depth 4, 6, ... N, 2^(N - depth + 4) trees built and let go.

struct Node {
    children: Option<(Box<Node>, Box<Node>)>,
}

fn build(depth: u32) -> Box<Node> {
    if depth == 0 {
        return Box::new(Node { children: None });
    }
    Box::new(Node {
        children: Some((build(depth - 1), build(depth - 1))),
    })
}

fn count(node: &Node) -> i64 {
    match &node.children {
        None => 1,
        Some((left, right)) => 1 + count(left) + count(right),
    }
}

fn main() {
    let n: u32 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(6);
    let max = n.max(6);
    {
        let stretch = build(max + 1);
        println!(
            "stretch tree of depth {}\t check: {}",
            max + 1,
            count(&stretch)
        );
    }
    let kept = build(max);
    let mut depth = 4;
    while depth <= max {
        let mut trees: i64 = 1;
        for _ in 0..max - depth + 4 {
            trees *= 2;
        }
        let mut check = 0;
        for _ in 0..trees {
            let tree = build(depth);
            check += count(&tree);
        }
        println!("{trees}\t trees of depth {depth}\t check: {check}");
        depth += 2;
    }
    println!("long lived tree of depth {max}\t check: {}", count(&kept));
}
