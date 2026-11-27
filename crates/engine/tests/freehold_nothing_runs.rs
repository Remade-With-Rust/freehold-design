//! FH-21, nothing in a file runs on open (Freehold). Design's only automation is its command scripts
//! (`script.run`: Window > Utilities > Scripts, the CLI's `script`, MCP). A script runs only when a
//! person runs it. These tests count what ran: frames made by a script's steps.
//!
//! Upstream behaves the same; the tests keep it so.

use std::path::PathBuf;

use designcraft_engine::Session;
use serde_json::json;

/// Three steps, each making one frame.
const SCRIPT: &str = "# three frames\nframe.create {\"rect\": [72, 72, 172, 172]}\nframe.create {\"rect\": [200, 72, 300, 172]}\nframe.create {\"rect\": [72, 200, 172, 300]}\n";

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("freehold-design-nothing-runs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn frames(s: &Session) -> usize {
    s.doc().map_or(0, |d| d.doc.spreads.iter().map(|sp| sp.items.len()).sum())
}

#[test]
fn opening_a_script_or_a_document_holding_one_runs_nothing_and_running_it_does() {
    let dir = folder();
    let mut s = Session::new();
    s.execute("file.new", &json!({})).unwrap();
    // The steps as a JSON array too, which `file.open` sniffs as JSON.
    let steps: Vec<&str> = SCRIPT.lines().filter(|l| l.starts_with("frame.create")).collect();
    let array = format!(
        "[{}]",
        steps.iter().map(|l| format!("{{\"command\": \"frame.create\", \"params\": {}}}", &l["frame.create ".len()..])).collect::<Vec<_>>().join(",")
    );
    for (name, text) in [("steps.dcscript", SCRIPT), ("steps.free-design-script", SCRIPT), ("steps.txt", SCRIPT), ("steps.json", array.as_str())] {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        let _ = s.execute("file.open", &json!({"path": path.to_string_lossy()}));
        let _ = s.execute("file.openBytes", &json!({"name": name, "base64": designcraft_engine::cmd::base64_encode(text.as_bytes())}));
        s.set_active(0);
    }
    assert_eq!(s.documents().len(), 1, "a script is not a document");
    assert_eq!(frames(&s), 0, "opening a script ran its steps");

    // A document whose text is a script: opening it runs nothing either.
    s.execute("frame.create", &json!({"rect": [72, 72, 400, 400], "content": "text", "text": SCRIPT, "caret": false})).unwrap();
    let doc = dir.join("holds-a-script.free-design");
    s.execute("file.saveAs", &json!({"path": doc.to_string_lossy()})).unwrap();
    let mut t = Session::new();
    t.execute("file.open", &json!({"path": doc.to_string_lossy()})).unwrap();
    assert_eq!(frames(&t), 1, "opening a document ran the script it holds");

    // The same steps run when a person runs them.
    t.execute("script.run", &json!({"text": SCRIPT})).unwrap();
    assert_eq!(frames(&t), 4, "the script runs when asked");
}
