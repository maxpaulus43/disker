use crate::format;
use crate::scan::{self, Engine, Progress};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

pub fn handled() -> bool {
    let arguments: Vec<String> = std::env::args().collect();
    let Some(at) = arguments.iter().position(|a| a == "--scan-report") else { return false };
    let Some(path) = arguments.get(at + 1) else { return true };
    let engine = if arguments.iter().any(|a| a == "--mft") { Engine::Mft } else { Engine::Walk };
    let started = Instant::now();
    let outcome = scan::run(&PathBuf::from(path), engine, &Arc::new(Progress::default()));
    let mut lines = vec![format!("engine {engine:?} elapsed {:.2}s", started.elapsed().as_secs_f64())];
    match outcome {
        Err(message) => lines.push(format!("error {message}")),
        Ok(tree) => {
            let root = tree.node(0);
            lines.push(format!("total {} ({} bytes) files {} nodes {}", format::bytes(root.size), root.size, root.files, tree.nodes.len()));
            for &child in root.children.iter().take(25) {
                let node = tree.node(child);
                lines.push(format!("{:>12}  {:>9} files  {:?}  {}", format::bytes(node.size), node.files, node.kind, node.name));
            }
        }
    }
    let text = lines.join("\n");
    match arguments.iter().position(|a| a == "--report-out").and_then(|i| arguments.get(i + 1)) {
        Some(out) => {
            let _ = std::fs::write(out, text);
        }
        None => println!("{text}"),
    }
    true
}
