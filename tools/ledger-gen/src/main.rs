// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// The ledger tool.
//
// Two jobs:
//
//   ledger-gen            render spec/ledger.toml into the documentation
//   ledger-gen --check    prove that the ledger's claims match the tree
//
// The check is what makes the process mechanical rather than aspirational. A
// row cannot claim a unit test that does not exist, cannot claim a hardware
// trace that is not in the repository, cannot advance past a stage without
// its evidence, and cannot sit in a module with no documentation page.
//
// Authority: spec/ledger.toml is the record; CLEAN-ROOM.md section 3 states
// the stages this enforces.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

use toml::Value;

const LEDGER: &str = "spec/ledger.toml";
const INDEX_OUT: &str = "docs/ledger.md";
const MODULE_OUT_DIR: &str = "docs/ledger";
const MODULE_DOCS_DIR: &str = "docs/modules";
const TRACE_DIR: &str = "crates/trace";
const COMPATIBILITY: &str = "docs/compatibility.md";

// The ladder follows the derivation, not the hardware: what the
// documentation says, what is written from it, what is tested against it,
// and whether the rest of the core uses it. A hardware trace and a title
// running are corroboration, recorded in the `integration` field, not
// stages on the way.
const STAGES: [&str; 4] = ["todo", "spec", "unit", "integrated"];
const LICENCES: [&str; 1] = ["LicenseRef-Spryte-Source-Available-1.0"];

// Some rows document the front end, which lives in the sibling `spryte`
// repository. Their tests are checked there: when a checkout is at $SPRYTE_DIR
// (default ../spryte) the claims are verified against it, and otherwise they
// are counted and reported as not checked from this repository.
const EXTERNAL_PREFIXES: [&str; 4] = [
    "crates/front/",
    "crates/library/",
    "crates/spryte-ios/",
    "tools/compat-gen/",
];
static UNCHECKED: AtomicUsize = AtomicUsize::new(0);

fn external_root() -> Option<PathBuf> {
    let dir = std::env::var_os("SPRYTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../spryte"));
    dir.is_dir().then_some(dir)
}

struct Routine {
    id: String,
    module: String,
    title: String,
    behaviour: String,
    authority: String,
    authority_kind: String,
    licence: String,
    basis: String,
    status: String,
    unit_test: String,
    integration: String,
    implementer: String,
    clone: String,
    date: String,
    notes: String,
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn load() -> Result<Vec<Routine>, String> {
    let raw = fs::read_to_string(LEDGER).map_err(|e| format!("{LEDGER}: {e}"))?;
    let parsed: Value = toml::from_str(&raw).map_err(|e| format!("{LEDGER}: {e}"))?;
    let rows = parsed
        .get("routine")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{LEDGER}: no [[routine]] rows"))?;

    let mut out = Vec::new();
    for row in rows {
        out.push(Routine {
            id: text(row, "id"),
            module: text(row, "module"),
            title: text(row, "title"),
            behaviour: text(row, "behaviour"),
            authority: text(row, "authority"),
            authority_kind: text(row, "authority_kind"),
            licence: text(row, "licence"),
            basis: text(row, "basis"),
            status: text(row, "status"),
            unit_test: text(row, "unit_test"),
            integration: text(row, "integration"),
            implementer: text(row, "implementer"),
            clone: text(row, "clone"),
            date: text(row, "date"),
            notes: text(row, "notes"),
        });
    }
    Ok(out)
}

fn stage_index(status: &str) -> Option<usize> {
    STAGES.iter().position(|s| *s == status)
}

fn module_page(module: &str) -> PathBuf {
    Path::new(MODULE_DOCS_DIR).join(format!("{module}.md"))
}

/// Check one routine's claims against the tree. Returns the problems found.
fn check_routine(routine: &Routine) -> Vec<String> {
    let mut problems = Vec::new();
    let where_ = &routine.id;

    if routine.id.is_empty() {
        problems.push("a row has no id".into());
        return problems;
    }
    if routine.module.is_empty() {
        problems.push(format!("{where_}: no module"));
    }
    if routine.title.is_empty() {
        problems.push(format!("{where_}: no title"));
    }
    if routine.behaviour.is_empty() {
        problems.push(format!("{where_}: no behaviour stated"));
    }
    if routine.authority.is_empty() {
        problems.push(format!("{where_}: no authority citation"));
    }
    if routine.basis.is_empty() {
        problems.push(format!("{where_}: no licence basis"));
    }
    if !LICENCES.contains(&routine.licence.as_str()) {
        problems.push(format!(
            "{where_}: licence {:?} is not one of {LICENCES:?}",
            routine.licence
        ));
    }
    let stage = match stage_index(&routine.status) {
        Some(stage) => stage,
        None => {
            problems.push(format!(
                "{where_}: status {:?} is not one of {STAGES:?}",
                routine.status
            ));
            return problems;
        }
    };

    if stage >= 2 && routine.unit_test.is_empty() {
        problems.push(format!(
            "{where_}: status {} needs a unit_test",
            routine.status
        ));
    }
    if !routine.unit_test.is_empty() {
        // "path::to::file.rs::test::name"
        let mut parts = routine.unit_test.split("::");
        let path = parts.next().unwrap_or_default();
        let test = parts.last().unwrap_or_default();
        let external = EXTERNAL_PREFIXES.iter().any(|p| path.starts_with(p));
        let resolved = if external {
            external_root().map(|root| root.join(path))
        } else {
            Some(PathBuf::from(path))
        };
        if external && resolved.is_none() {
            UNCHECKED.fetch_add(1, Ordering::Relaxed);
        } else if !resolved.as_deref().is_some_and(Path::exists) {
            problems.push(format!("{where_}: unit test file {path} does not exist"));
        } else if let Ok(source) = fs::read_to_string(resolved.unwrap()) {
            if !source.contains(&format!("fn {test}")) {
                problems.push(format!(
                    "{where_}: {path} has no test function named {test}"
                ));
            }
        }
    }

    // Corroboration, if the row claims any, must use a prefix:
    //   trace:<file>   a hardware trace file under crates/trace
    //   title:<name>   a title entry in docs/compatibility.md
    //   bundle:<name>  a bundled-ROM/software-bundle entry in docs/compatibility.md
    if !routine.integration.is_empty() {
        let compat_has = |needle: &str| -> bool {
            !needle.is_empty()
                && Path::new(COMPATIBILITY).exists()
                && fs::read_to_string(COMPATIBILITY)
                    .map(|text| text.contains(needle))
                    .unwrap_or(false)
        };
        if let Some(rest) = routine.integration.strip_prefix("trace:") {
            let rest = rest.trim();
            let trace = Path::new(TRACE_DIR).join(rest);
            let valid = trace.is_file()
                && fs::canonicalize(&trace)
                    .and_then(|path| Ok(path.starts_with(fs::canonicalize(TRACE_DIR)?)))
                    .unwrap_or(false);
            if rest.is_empty() || !valid {
                problems.push(format!(
                    "{where_}: trace {rest:?} does not exist under {TRACE_DIR}"
                ));
            }
        } else if let Some(rest) = routine.integration.strip_prefix("title:") {
            let rest = rest.trim();
            if !compat_has(rest) {
                problems.push(format!(
                    "{where_}: title {rest:?} is not a row of {COMPATIBILITY}"
                ));
            }
        } else if let Some(rest) = routine.integration.strip_prefix("bundle:") {
            let rest = rest.trim();
            if !compat_has(rest) {
                problems.push(format!(
                    "{where_}: bundle {rest:?} is not recorded in {COMPATIBILITY}"
                ));
            }
        } else {
            problems.push(format!(
                "{where_}: integration {:?} must start with trace:, title:, or bundle:",
                routine.integration
            ));
        }
    }

    // At "integrated" the module has to be used by the rest of the core.
    if stage >= 3 {
        let used = fs::read_dir("crates/core/src")
            .map(|entries| {
                entries.filter_map(|e| e.ok()).any(|e| {
                    e.path().extension().is_some_and(|x| x == "rs")
                        && e.file_name() != format!("{}.rs", routine.module).as_str()
                        && fs::read_to_string(e.path())
                            .map(|text| text.contains(&format!("mod {};", routine.module)))
                            .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        if !used {
            problems.push(format!(
                "{where_}: status {} needs the module used by another one",
                routine.status
            ));
        }
    }
    if stage >= 1 && routine.implementer.is_empty() && routine.status != "todo" {
        problems.push(format!(
            "{where_}: status {} needs an implementer",
            routine.status
        ));
    }
    if stage >= 1 && routine.clone.is_empty() && routine.status != "todo" {
        problems.push(format!(
            "{where_}: status {} needs a clone path",
            routine.status
        ));
    }

    if !routine.module.is_empty() && !module_page(&routine.module).exists() {
        problems.push(format!(
            "{where_}: module {} has no page at {}",
            routine.module,
            module_page(&routine.module).display()
        ));
    }

    problems
}

fn render_index(routines: &[Routine]) -> String {
    let mut by_module: BTreeMap<&str, Vec<&Routine>> = BTreeMap::new();
    for routine in routines {
        by_module
            .entry(routine.module.as_str())
            .or_default()
            .push(routine);
    }

    let mut out = String::new();
    out.push_str("<!-- Generated by tools/ledger-gen from spec/ledger.toml. Do not edit. -->\n\n");
    out.push_str("# The ledger\n\n");
    out.push_str(
        "Every routine this project implements, where its behaviour comes from, and \
         what evidence exists for it. Generated from `spec/ledger.toml`; the claims in \
         it are checked against the tree by `cargo run -p ledger-gen -- --check`.\n\n",
    );
    out.push_str("| Routine | Module | Status | Licence | Authority |\n");
    out.push_str("|---|---|---|---|---|\n");
    for (module, rows) in &by_module {
        for routine in rows {
            out.push_str(&format!(
                "| [{}](ledger/{}.md#{}) | {} | {} | {} | {} |\n",
                routine.id,
                routine.module,
                routine.id,
                module,
                routine.status,
                routine.licence,
                routine.authority
            ));
        }
    }
    out.push_str("\n## Stages\n\n");
    out.push_str("| Stage | Meaning |\n|---|---|\n");
    out.push_str("| `todo` | not started |\n");
    out.push_str("| `spec` | behaviour identified, with a citation |\n");
    out.push_str("| `unit` | implemented, with a passing unit test |\n");
    out.push_str("| `integrated` | used by the rest of the core |\n\n");
    out.push_str(
        "Two things corroborate a row rather than advance its stage, recorded in the \
         `integration` field: a golden trace from real hardware, under `crates/trace`, \
         or a title from the compatibility list.\n\n",
    );
    out.push_str(&format!(
        "{} routines across {} modules.\n",
        routines.len(),
        by_module.len()
    ));
    out
}

fn render_module(module: &str, routines: &[&Routine]) -> String {
    let mut out = String::new();
    out.push_str("<!-- Generated by tools/ledger-gen from spec/ledger.toml. Do not edit. -->\n\n");
    out.push_str(&format!("# {module}\n\n"));
    out.push_str("| Routine | Status | Licence | Behaviour | Authority |\n");
    out.push_str("|---|---|---|---|---|\n");
    for routine in routines {
        out.push_str(&format!(
            "| <a id=\"{}\"></a>`{}` | {} | {} | {} | {} |\n",
            routine.id,
            routine.title,
            routine.status,
            routine.licence,
            routine.behaviour.replace('|', "\\|"),
            routine.authority.replace('|', "\\|")
        ));
    }
    out.push_str("\n## Detail\n\n");
    for routine in routines {
        out.push_str(&format!("### {}\n\n", routine.id));
        out.push_str(&format!("**{}.** {}\n\n", routine.title, routine.behaviour));
        out.push_str(&format!(
            "- Authority ({}): {}\n- Licence: {} — {}\n",
            routine.authority_kind, routine.authority, routine.licence, routine.basis
        ));
        if !routine.unit_test.is_empty() {
            out.push_str(&format!("- Unit test: `{}`\n", routine.unit_test));
        }
        if !routine.integration.is_empty() {
            let label = if routine.integration.starts_with("trace:") {
                "Hardware trace"
            } else if routine.integration.starts_with("title:") {
                "Title corroboration"
            } else if routine.integration.starts_with("bundle:") {
                "Bundle corroboration"
            } else {
                "Corroboration"
            };
            out.push_str(&format!("- {label}: `{}`\n", routine.integration));
        }
        if !routine.implementer.is_empty() {
            out.push_str(&format!(
                "- Implemented by: {}{}\n",
                routine.implementer,
                if routine.date.is_empty() {
                    String::new()
                } else {
                    format!(" on {}", routine.date)
                }
            ));
        }
        if !routine.clone.is_empty() {
            out.push_str(&format!("- Clone: `{}`\n", routine.clone));
        }
        if !routine.notes.is_empty() {
            out.push_str(&format!("- Notes: {}\n", routine.notes));
        }
        out.push('\n');
    }
    out
}

fn write_if_changed(path: &Path, contents: &str) -> bool {
    // Preserve an explicit licence header when regenerating a module page.
    let existing = fs::read_to_string(path).ok();
    let contents = match existing.as_deref().and_then(|text| text.lines().next()) {
        Some(header) if header.starts_with("<!-- SPDX-License-Identifier: ") => {
            format!("{header}\n\n{contents}")
        }
        _ => contents.to_owned(),
    };
    let changed = existing.as_deref() != Some(contents.as_str());
    if changed {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, contents);
    }
    changed
}

fn main() -> ExitCode {
    let check = std::env::args().any(|a| a == "--check");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf();
    if let Err(e) = std::env::set_current_dir(&root) {
        eprintln!("cannot enter {root:?}: {e}");
        return ExitCode::FAILURE;
    }

    let routines = match load() {
        Ok(routines) => routines,
        Err(e) => {
            eprintln!("ledger-gen: {e}");
            return ExitCode::FAILURE;
        }
    };

    if check {
        let mut problems = Vec::new();
        for routine in &routines {
            problems.extend(check_routine(routine));
        }
        if !problems.is_empty() {
            eprintln!("ledger-gen: the ledger does not match the tree:");
            for problem in &problems {
                eprintln!("  - {problem}");
            }
            return ExitCode::FAILURE;
        }
        println!(
            "ledger-gen: {} routines check out against the tree",
            routines.len()
        );
        let unchecked = UNCHECKED.load(Ordering::Relaxed);
        if unchecked > 0 {
            println!(
                "ledger-gen: {unchecked} claims about the front end were not checked: \
                 no spryte checkout at $SPRYTE_DIR or ../spryte"
            );
        }
        return ExitCode::SUCCESS;
    }

    let mut changed = Vec::new();
    if write_if_changed(Path::new(INDEX_OUT), &render_index(&routines)) {
        changed.push(INDEX_OUT.to_string());
    }
    let mut by_module: BTreeMap<&str, Vec<&Routine>> = BTreeMap::new();
    for routine in &routines {
        by_module
            .entry(routine.module.as_str())
            .or_default()
            .push(routine);
    }
    for (module, rows) in &by_module {
        let path = Path::new(MODULE_OUT_DIR).join(format!("{module}.md"));
        if write_if_changed(&path, &render_module(module, rows)) {
            changed.push(path.display().to_string());
        }
    }
    if changed.is_empty() {
        println!("ledger-gen: documentation already up to date");
    } else {
        for path in changed {
            println!("ledger-gen: wrote {path}");
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_routine(integration: &str) -> Routine {
        Routine {
            id: "madam.player_bus".into(),
            module: "madam".into(),
            title: "Sample".into(),
            behaviour: "Sample behaviour".into(),
            authority: "Sample authority".into(),
            authority_kind: "hardware".into(),
            licence: "LicenseRef-Spryte-Source-Available-1.0".into(),
            basis: "Sample basis".into(),
            status: "unit".into(),
            unit_test: "crates/core/src/madam/player_bus.rs::transfer::control_port_stack_transfers_word_pairs_and_interrupts_at_end".into(),
            integration: integration.into(),
            implementer: "Test".into(),
            clone: "$HOME/projects/agents/player-bus".into(),
            date: "2026-11-23".into(),
            notes: String::new(),
        }
    }

    #[test]
    fn integration_requires_valid_prefix() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root");
        std::env::set_current_dir(root).expect("cd workspace root");

        assert!(
            check_routine(&sample_routine("bundle:Brief 053 bundled ROM self-test")).is_empty()
        );

        let unprefixed = check_routine(&sample_routine("Brief 053 bundled ROM self-test"));
        assert!(
            unprefixed
                .iter()
                .any(|p| p.contains("must start with trace:, title:, or bundle:")),
            "expected prefix error, got {unprefixed:?}"
        );

        let missing_trace = check_routine(&sample_routine("trace:nonexistent.trace"));
        assert!(
            missing_trace
                .iter()
                .any(|p| p.contains("does not exist under crates/trace")),
            "expected missing trace error, got {missing_trace:?}"
        );

        for invalid in ["trace:src", "trace:../core/Cargo.toml"] {
            let problems = check_routine(&sample_routine(invalid));
            assert!(
                problems.iter().any(|p| p.contains("under crates/trace")),
                "expected invalid trace error for {invalid}, got {problems:?}"
            );
        }

        let mut no_clone = sample_routine("");
        no_clone.clone.clear();
        let missing_clone = check_routine(&no_clone);
        assert!(
            missing_clone
                .iter()
                .any(|p| p.contains("needs a clone path")),
            "expected missing clone error, got {missing_clone:?}"
        );
    }
}
