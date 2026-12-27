//! Anchor sends one JSON message per line on stdin. Print one per line to reply.

use std::io::stdin;

use serde_json::{Value, json};

fn show(count: u32) {
    let ui = json!({"type": "ui", "tree": {"type": "vstack", "children": [
        {"type": "metric", "label": "Pressed", "value": count.to_string(), "unit": "times"},
        {"type": "button", "id": "press", "label": "Press me", "tone": "primary"},
    ]}});
    println!("{ui}");
}

fn main() {
    let mut count = 0;
    show(count);
    for line in stdin().lines().map_while(Result::ok) {
        let message: Value = serde_json::from_str(&line).unwrap_or_default();
        if message["action_id"] == "press" {
            count += 1;
            show(count);
        }
    }
}
