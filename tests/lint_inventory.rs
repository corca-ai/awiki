use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn lint(root: &Path, inventory: &[u8], extra: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_awiki"))
        .current_dir(root)
        .args(["lint", "-root", ".", "-recursive", "-files0", "-json"])
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(inventory).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn explicit_inventory_keeps_hidden_literal_paths_and_root_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join(".agents")).unwrap();
    fs::write(
        root.join("awiki.toml"),
        "[lint.rules]\nbroken-document-link='error'\nfirst-block-paragraph='error'\n",
    )
    .unwrap();
    fs::write(root.join("Root.md"), "See [hidden](.agents/Note.md).\n").unwrap();
    fs::write(root.join(".agents/Note.md"), "See [root](../Root.md).\n").unwrap();
    let literal = if cfg!(windows) {
        ".agents/[literal] name.md"
    } else {
        ".agents/[literal]\nname.md"
    };
    fs::write(root.join(literal), "See [root](../Root.md).\n").unwrap();
    fs::write(root.join("Unselected.md"), "[[Missing]]\n").unwrap();
    let inventory = format!("Root.md\0.agents/Note.md\0{literal}\0");
    let out = lint(root, inventory.as_bytes(), &[]);
    assert!(out.status.success(), "{out:?}");
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["documents"], 3);
    assert_eq!(value["errors"], 0);
    fs::write(root.join(".agents/Note.md"), "See [[Missing]].\n").unwrap();
    let out = lint(root, inventory.as_bytes(), &[]);
    assert_eq!(out.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["path"] == ".agents/Note.md" && d["rule"] == "broken-document-link"));
    fs::write(
        root.join(".agents/Note.md"),
        "## Heading first\n\nSee [root](../Root.md).\n",
    )
    .unwrap();
    let out = lint(root, inventory.as_bytes(), &[]);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["path"] == ".agents/Note.md" && d["rule"] == "first-block-paragraph"));
}

#[test]
fn inventory_refuses_unknown_or_ambiguous_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("Root.md"), "A root.\n").unwrap();
    fs::write(root.join("config.toml"), "").unwrap();
    for inventory in [
        b"".as_slice(),
        b"Root.md\0\0",
        b"Root.md\0Root.md\0",
        b"../Root.md\0",
        b"Missing.md\0",
        b"config.toml\0",
        b"\xff\0",
    ] {
        let out = lint(root, inventory, &[]);
        assert_eq!(
            out.status.code(),
            Some(1),
            "input={inventory:?} output={out:?}"
        );
    }
    let absolute = format!("{}\0", root.join("Root.md").display());
    assert_eq!(lint(root, absolute.as_bytes(), &[]).status.code(), Some(1));
    assert_eq!(
        lint(root, b"", &["-include", "Root.md"]).status.code(),
        Some(1)
    );
}

#[cfg(unix)]
#[test]
fn inventory_refuses_symlink_files_and_parent_components() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("pages")).unwrap();
    fs::write(root.join("pages/Root.md"), "A root.\n").unwrap();
    std::os::unix::fs::symlink("pages/Root.md", root.join("Alias.md")).unwrap();
    std::os::unix::fs::symlink("pages", root.join("alias-dir")).unwrap();
    for inventory in [b"Alias.md\0".as_slice(), b"alias-dir/Root.md\0"] {
        assert_eq!(lint(root, inventory, &[]).status.code(), Some(1));
    }
}
