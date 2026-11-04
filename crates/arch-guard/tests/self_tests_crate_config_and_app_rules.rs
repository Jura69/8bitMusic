// SPDX-License-Identifier: GPL-3.0-or-later

//! Self-tests for crate graph, lint configuration, product identity and Tauri command
//! registration rules.

pub mod support;

use support::{TempRepo, assert_clean, assert_red};

fn krate(t: &TempRepo, dir: &str, name: &str, deps: &str) {
    let toml = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n{deps}\n[lints]\nworkspace = true\n"
    );
    t.write(&format!("{dir}/Cargo.toml"), &toml);
    t.rs(&format!("{dir}/src/lib.rs"), "#![forbid(unsafe_code)]\n");
}

const GRAPH_RULES: &str = "[[crate]]\nname = \"low0\"\npath = \"crates/low0\"\ntier = \"0\"\nunsafe = \"forbid\"\nexternal_deps = []\n\n[[crate]]\nname = \"devc\"\npath = \"crates/devc\"\ntier = \"dev\"\nunsafe = \"forbid\"\n\n[[transitive_ban]]\nfrom = [\"demo\"]\nto = [\"banned*\"]\nreason = \"r\"\n";

fn workspace(members: &str) -> String {
    format!(
        "[workspace]\nresolver = \"2\"\nmembers = [{members}]\n\n[workspace.lints.rust]\nunsafe_op_in_unsafe_fn = \"deny\"\n\n[workspace.lints.clippy]\nallow_attributes = {{ level = \"deny\", priority = 1 }}\n\n[profile.release]\noverflow-checks = true\n"
    )
}

#[test]
fn crate_layering_red_for_upward_dev_external_and_transitive_edges() {
    let t = TempRepo::new();
    t.write("Cargo.toml", &workspace("\"crates/demo\", \"crates/low0\", \"crates/devc\", \"crates/ext\", \"crates/banned-x\""));
    krate(
        &t,
        "crates/low0",
        "low0",
        "[dependencies]\ndemo = { path = \"../demo\" }\next = { path = \"../ext\" }\n",
    );
    krate(
        &t,
        "crates/demo",
        "demo",
        "[dependencies]\ndevc = { path = \"../devc\" }\next = { path = \"../ext\" }\n",
    );
    krate(&t, "crates/devc", "devc", "");
    krate(
        &t,
        "crates/ext",
        "ext",
        "[dependencies]\nbanned-x = { path = \"../banned-x\" }\n",
    );
    krate(&t, "crates/banned-x", "banned-x", "");
    let v = t.raw("crate_layering", GRAPH_RULES);
    assert_red(&v, "crate_layering", "crates/low0/Cargo.toml");
    assert_red(&v, "crate_layering", "crates/demo/Cargo.toml");
    assert_red(&v, "crate_layering", "Cargo.lock");
    let items: Vec<_> = v.iter().filter_map(|x| x.item.as_deref()).collect();
    assert!(
        items.contains(&"demo") && items.contains(&"devc") && items.contains(&"ext"),
        "{items:?}"
    );

    let t = TempRepo::new();
    t.write(
        "Cargo.toml",
        &workspace("\"crates/demo\", \"crates/low0\", \"crates/devc\""),
    );
    krate(&t, "crates/low0", "low0", "");
    krate(
        &t,
        "crates/demo",
        "demo",
        "[dependencies]\nlow0 = { path = \"../low0\" }\n[dev-dependencies]\ndevc = { path = \"../devc\" }\n",
    );
    krate(
        &t,
        "crates/devc",
        "devc",
        "[dependencies]\nlow0 = { path = \"../low0\" }\n",
    );
    assert_clean(&t.raw("crate_layering", GRAPH_RULES));
}

fn config_tree() -> TempRepo {
    let t = TempRepo::new();
    t.write(
        "Cargo.toml",
        &workspace("\"crates/demo\", \"app/src-tauri\""),
    );
    krate(&t, "crates/demo", "demo", "");
    krate(&t, "app/src-tauri", "bitmusic-app", "");
    t.write(
        "tools/policy/protected-paths.txt",
        "# list\nCargo.toml\ncrates/arch-guard/**\n",
    );
    t
}

#[test]
fn lint_config_intact_red_for_each_loosening() {
    assert_clean(&config_tree().raw("lint_config_intact", ""));
    let cases: [(&str, &str, &str); 5] = [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/demo\", \"app/src-tauri\"]\n[workspace.lints.rust]\nunsafe_op_in_unsafe_fn = \"warn\"\n",
            "Cargo.toml",
        ),
        ("crates/demo/clippy.toml", "", "crates/demo/clippy.toml"),
        (
            ".cargo/config.toml",
            "[build]\nrustflags = []\n",
            ".cargo/config.toml",
        ),
        (
            "tools/policy/protected-paths.txt",
            "Cargo.toml\n",
            "tools/policy/protected-paths.txt",
        ),
        (
            "crates/demo/Cargo.toml",
            "[package]\nname = \"demo\"\nautotests = false\n[lints]\nworkspace = true\n",
            "crates/demo/Cargo.toml",
        ),
    ];
    for (rel, content, flagged) in cases {
        let t = config_tree();
        t.write(rel, content);
        assert_red(
            &t.raw("lint_config_intact", ""),
            "lint_config_intact",
            flagged,
        );
    }
    let t = config_tree();
    std::fs::remove_file(t.root.join("tools/policy/protected-paths.txt")).expect("rm");
    let path = "tools/policy/protected-paths.txt";
    assert_red(&t.raw("lint_config_intact", ""), "lint_config_intact", path);
}

#[test]
fn product_name_red_when_identity_contains_asio() {
    let t = TempRepo::new();
    t.write("app/src-tauri/tauri.conf.json", r#"{"productName":"8bit Asio Player","identifier":"io.x","app":{"windows":[{"title":"8bitMusic"}]}}"#);
    let path = "app/src-tauri/tauri.conf.json";
    assert_red(&t.raw("product_name", ""), "product_name", path);
    t.write(path, r#"{"productName":"8bitMusic","identifier":"io.x","app":{"windows":[{"title":"8bitMusic"}]}}"#);
    t.write(
        "app/src-tauri/Cargo.toml",
        "[package]\nname = \"bitmusic-app\"\n",
    );
    assert_clean(&t.raw("product_name", ""));
}

fn tauri_app(ts: &str) -> TempRepo {
    let t = TempRepo::new();
    t.rs(
        "app/src-tauri/src/commands/c.rs",
        "#[tauri::command]\npub fn ping() {}\n#[tauri::command]\npub fn pong() {}\n",
    );
    t.rs(
        "app/src-tauri/src/main.rs",
        "fn main() { b.invoke_handler(tauri::generate_handler![commands::c::ping, pong]); }\n",
    );
    t.rs(
        "app/src-tauri/build.rs",
        "const ALLOWED_COMMANDS: &[&str] = &[\"ping\", \"pong\"];\n",
    );
    t.write(
        "app/src-tauri/capabilities/default.json",
        r#"{"permissions":["core:default","allow-ping","allow-pong"]}"#,
    );
    t.write("app/src/lib/api/commands.ts", ts);
    t
}

#[test]
fn tauri_command_registration_requires_all_five_places() {
    let full = "invoke<void>('ping')\nawait invoke<Map<string, number[]>>(\"pong\", { a })\n";
    assert_clean(&tauri_app(full).raw("tauri_command_registration", ""));
    let v = tauri_app("invoke<void>('ping')\n").raw("tauri_command_registration", "");
    assert_red(
        &v,
        "tauri_command_registration",
        "app/src-tauri/src/main.rs",
    );
    assert!(
        v[0].what.contains("`pong`") && v[0].what.contains("commands.ts"),
        "{}",
        v[0]
    );
}
