#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use serde::Deserialize;
use serde_yaml_ng::{Deserializer, Value as YamlValue};

const WORKFLOWS_USES_PREFIX: &str = "Seduce0068/workflows/";

fn git_changed_files(spec: &str) -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .args([
            "-c",
            "core.quotepath=false",
            "log",
            "--format=",
            "--name-only",
            "--diff-filter=ACMR",
            spec,
        ])
        .output()
        .map_err(|e| format!("failed to run git log: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git log failed (exit {:?}): {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let set: BTreeSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    Ok(set.into_iter().collect())
}

fn check_syntax_text(ext: &str, text: &str) -> Result<bool, String> {
    match ext {
        "yml" | "yaml" => {
            for doc in Deserializer::from_str(text) {
                YamlValue::deserialize(doc).map_err(|e| e.to_string())?;
            }
            Ok(true)
        }
        "json" => {
            serde_json::from_str::<serde_json::Value>(text).map_err(|e| e.to_string())?;
            Ok(true)
        }
        "toml" => {
            toml::from_str::<toml::Value>(text).map_err(|e| e.to_string())?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn is_lower_hex_sha40(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_sha_pinned(uses_val: &str) -> bool {
    let Some((name, ref_part)) = uses_val.rsplit_once('@') else {
        return false;
    };
    !name.is_empty() && !name.contains('@') && is_lower_hex_sha40(ref_part)
}

fn is_excluded_uses(uses_val: &str) -> bool {
    uses_val.starts_with("./") || uses_val.starts_with("docker://")
}

fn check_sha_pins_yaml(text: &str) -> Result<(usize, Vec<String>), String> {
    let data: YamlValue = serde_yaml_ng::from_str(text).map_err(|e| e.to_string())?;
    let mut checked = 0usize;
    let mut errors = Vec::new();
    let Some(jobs) = data.get("jobs").and_then(YamlValue::as_mapping) else {
        return Ok((0, errors));
    };
    for (job_key, job_val) in jobs {
        let Some(job_name) = job_key.as_str() else {
            continue;
        };
        let Some(job_map) = job_val.as_mapping() else {
            continue;
        };
        if let Some(job_uses) = job_map.get("uses").and_then(YamlValue::as_str)
            && !is_excluded_uses(job_uses)
        {
            checked += 1;
            if !is_sha_pinned(job_uses) {
                errors.push(format!("job '{job_name}' uses unpinned ref: {job_uses}"));
            }
        }
        if let Some(steps) = job_map.get("steps").and_then(YamlValue::as_sequence) {
            for (idx, step) in steps.iter().enumerate() {
                if let Some(step_uses) = step
                    .as_mapping()
                    .and_then(|m| m.get("uses"))
                    .and_then(YamlValue::as_str)
                    && !is_excluded_uses(step_uses)
                {
                    checked += 1;
                    if !is_sha_pinned(step_uses) {
                        errors.push(format!(
                            "job '{job_name}' step #{idx} uses unpinned ref: {step_uses}"
                        ));
                    }
                }
            }
        }
    }
    Ok((checked, errors))
}

fn runs_on_contains_ubuntu_latest(runs_on: Option<&YamlValue>) -> bool {
    match runs_on {
        Some(YamlValue::String(value)) => value == "ubuntu-latest",
        Some(YamlValue::Sequence(values)) => values
            .iter()
            .any(|value| value.as_str() == Some("ubuntu-latest")),
        _ => false,
    }
}

fn check_drift_uses(
    uses_val: &str,
    location: &str,
    expected_workflows_sha: Option<&str>,
    errors: &mut Vec<String>,
) {
    if is_excluded_uses(uses_val) {
        return;
    }
    if !is_sha_pinned(uses_val) {
        errors.push(format!("unpinned uses in {location}: {uses_val}"));
        return;
    }
    if let Some(expected) = expected_workflows_sha
        && uses_val.starts_with(WORKFLOWS_USES_PREFIX)
        && let Some((_, actual_sha)) = uses_val.split_once('@')
        && actual_sha != expected
    {
        errors.push(format!(
            "Seduce0068/workflows SHA drift in {location}: actual={actual_sha} expected={expected}"
        ));
    }
}

fn check_drift_yaml(
    text: &str,
    allow_ubuntu_latest: bool,
    expected_workflows_sha: Option<&str>,
) -> Result<Vec<String>, String> {
    let data: YamlValue = serde_yaml_ng::from_str(text).map_err(|e| e.to_string())?;
    let mut errors = Vec::new();
    let Some(jobs) = data.get("jobs").and_then(YamlValue::as_mapping) else {
        return Ok(errors);
    };
    for (job_key, job_val) in jobs {
        let Some(job_name) = job_key.as_str() else {
            continue;
        };
        let Some(job_map) = job_val.as_mapping() else {
            continue;
        };
        if !allow_ubuntu_latest && runs_on_contains_ubuntu_latest(job_map.get("runs-on")) {
            errors.push(format!("unpinned runner ubuntu-latest in job {job_name}"));
        }
        if let Some(job_uses) = job_map.get("uses").and_then(YamlValue::as_str) {
            check_drift_uses(
                job_uses,
                &format!("job {job_name}"),
                expected_workflows_sha,
                &mut errors,
            );
        }
        if let Some(steps) = job_map.get("steps").and_then(YamlValue::as_sequence) {
            for (idx, step) in steps.iter().enumerate() {
                if let Some(step_uses) = step
                    .as_mapping()
                    .and_then(|m| m.get("uses"))
                    .and_then(YamlValue::as_str)
                {
                    check_drift_uses(
                        step_uses,
                        &format!("job {job_name} step #{idx}"),
                        expected_workflows_sha,
                        &mut errors,
                    );
                }
            }
        }
    }
    Ok(errors)
}

struct DriftOutcome {
    workflow_count: usize,
    errors: Vec<(String, String)>,
}

fn check_drift_workflows(
    wf_dir: &Path,
    allow_ubuntu_latest: bool,
    expected_workflows_sha: Option<&str>,
) -> Result<Option<DriftOutcome>, String> {
    if !wf_dir.is_dir() {
        return Ok(None);
    }
    let mut names = Vec::new();
    let entries =
        fs::read_dir(wf_dir).map_err(|e| format!("failed to read {}: {e}", wf_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("failed to read {}: {e}", wf_dir.display()))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if name.ends_with(".yml") || name.ends_with(".yaml") {
            names.push(name.to_string());
        }
    }
    names.sort();
    let mut errors = Vec::new();
    for name in &names {
        let rel = format!(".github/workflows/{name}");
        let path = wf_dir.join(name);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                errors.push((rel, format!("failed to read workflow: {e}")));
                continue;
            }
        };
        match check_drift_yaml(&text, allow_ubuntu_latest, expected_workflows_sha) {
            Ok(messages) => {
                for message in messages {
                    errors.push((rel.clone(), message));
                }
            }
            Err(message) => errors.push((rel, format!("invalid workflow YAML: {message}"))),
        }
    }
    Ok(Some(DriftOutcome {
        workflow_count: names.len(),
        errors,
    }))
}

fn run_drift(args: &[String]) -> ExitCode {
    let mut allow_ubuntu_latest = false;
    let mut expected_workflows_sha: Option<String> = None;
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--allow-ubuntu-latest" => allow_ubuntu_latest = true,
            "--expected-workflows-sha" => {
                let Some(value) = args.get(idx + 1) else {
                    eprintln!("--expected-workflows-sha requires a 40-char lowercase hex SHA");
                    return ExitCode::from(2);
                };
                expected_workflows_sha = Some(value.clone());
                idx += 1;
            }
            other => {
                eprintln!("unknown option for drift: {other}");
                eprintln!(
                    "usage: wf-check drift [--allow-ubuntu-latest] [--expected-workflows-sha <40-hex>]"
                );
                return ExitCode::from(2);
            }
        }
        idx += 1;
    }
    if let Some(expected) = expected_workflows_sha.as_deref()
        && !is_lower_hex_sha40(expected)
    {
        println!(
            "::error::expected_workflows_sha must be a 40-char lowercase hex SHA: {expected:?}"
        );
        return ExitCode::FAILURE;
    }
    let wf_dir = Path::new(".github/workflows");
    let outcome = match check_drift_workflows(
        wf_dir,
        allow_ubuntu_latest,
        expected_workflows_sha.as_deref(),
    ) {
        Ok(Some(outcome)) => outcome,
        Ok(None) => {
            println!("No .github/workflows directory; skipping drift check.");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("::error::{message}");
            return ExitCode::FAILURE;
        }
    };
    if !outcome.errors.is_empty() {
        for (rel, message) in &outcome.errors {
            println!("::error file={rel}::{message}");
        }
        eprintln!("Found {} CI drift issue(s).", outcome.errors.len());
        return ExitCode::FAILURE;
    }
    println!(
        "CI drift check passed across {} workflow file(s).",
        outcome.workflow_count
    );
    ExitCode::SUCCESS
}

fn is_workflow_path(rel: &str) -> bool {
    let Some(rest) = rel.strip_prefix(".github/workflows/") else {
        return false;
    };
    !rest.contains('/') && (rest.ends_with(".yml") || rest.ends_with(".yaml"))
}

fn run_syntax(spec: &str) -> ExitCode {
    let files = match git_changed_files(spec) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("::error::{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut checked = 0usize;
    let mut errors = Vec::new();
    for rel in files {
        let p = Path::new(&rel);
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "yml" | "yaml" | "json" | "toml") {
            continue;
        }
        match fs::read_to_string(p)
            .map_err(|e| e.to_string())
            .and_then(|t| check_syntax_text(&ext, &t))
        {
            Ok(true) => checked += 1,
            Ok(false) => {}
            Err(msg) => errors.push((rel, msg)),
        }
    }
    if !errors.is_empty() {
        for (rel, msg) in errors {
            println!("::error file={rel}::設定ファイルの構文エラーを検知しました: {msg}");
        }
        return ExitCode::FAILURE;
    }
    println!("Verified syntax of {checked} changed YAML/JSON/TOML files");
    ExitCode::SUCCESS
}

fn run_sha_pin(spec: &str) -> ExitCode {
    let files = match git_changed_files(spec) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("::error::{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut checked = 0usize;
    let mut errors = Vec::new();
    for rel in files.into_iter().filter(|r| is_workflow_path(r)) {
        let p = Path::new(&rel);
        if !p.is_file() {
            continue;
        }
        match fs::read_to_string(p)
            .map_err(|e| e.to_string())
            .and_then(|t| check_sha_pins_yaml(&t))
        {
            Ok((c, errs)) => {
                checked += c;
                for msg in errs {
                    errors.push((rel.clone(), msg));
                }
            }
            Err(msg) => errors.push((rel, msg)),
        }
    }
    if !errors.is_empty() {
        for (rel, msg) in errors {
            println!("::error file={rel}::GitHub Actions の 40 桁 SHA ピン留め違反: {msg}");
        }
        return ExitCode::FAILURE;
    }
    println!("Verified 40-char SHA pinning for {checked} workflow uses entries");
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: wf-check <syntax|sha-pin> <git-range-spec>");
        eprintln!(
            "       wf-check drift [--allow-ubuntu-latest] [--expected-workflows-sha <40-hex>]"
        );
        return ExitCode::from(2);
    }
    match args[1].as_str() {
        "syntax" | "sha-pin" => {
            if args.len() != 3 {
                eprintln!("usage: wf-check <syntax|sha-pin> <git-range-spec>");
                return ExitCode::from(2);
            }
            if args[1] == "syntax" {
                run_syntax(&args[2])
            } else {
                run_sha_pin(&args[2])
            }
        }
        "drift" => run_drift(&args[2..]),
        other => {
            eprintln!("unknown subcommand: {other} (expected 'syntax', 'sha-pin', or 'drift')");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_validates_yaml_json_toml() {
        assert_eq!(check_syntax_text("yml", "a: 1\n---\nb: 2\n"), Ok(true));
        assert!(check_syntax_text("yml", "a: [1, 2").is_err());
        assert_eq!(check_syntax_text("json", r#"{"ok": true}"#), Ok(true));
        assert!(check_syntax_text("json", r#"{"ok": }"#).is_err());
        assert_eq!(check_syntax_text("toml", "[pkg]\nname = \"a\"\n"), Ok(true));
        assert!(check_syntax_text("toml", "[pkg\nname =").is_err());
    }

    #[test]
    fn sha_pin_checks_jobs_and_steps() {
        let valid = r#"
jobs:
  a:
    uses: Seduce0068/workflows/.github/workflows/lint-gates.yml@af1cd56925f3e9ab13f089aeb163035523cd3f77
  b:
    steps:
      - uses: ./local
      - uses: docker://alpine:3.20
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
"#;
        let (checked, errs) = check_sha_pins_yaml(valid).unwrap();
        assert_eq!(checked, 2);
        assert!(errs.is_empty());

        let invalid = r#"
jobs:
  a:
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@AF1CD56925F3E9AB13F089AEB163035523CD3F77
"#;
        let (checked, errs) = check_sha_pins_yaml(invalid).unwrap();
        assert_eq!(checked, 2);
        assert_eq!(errs.len(), 2);
    }

    #[test]
    fn expected_sha_validation_requires_lowercase_40_hex() {
        assert!(is_lower_hex_sha40(&"a".repeat(40)));
        assert!(!is_lower_hex_sha40(&"A".repeat(40)));
        assert!(!is_lower_hex_sha40(&"a".repeat(39)));
        assert!(!is_lower_hex_sha40(&"g".repeat(40)));
    }

    #[test]
    fn drift_detects_unpinned_runner_string_and_list() {
        let single = r#"
jobs:
  a:
    runs-on: ubuntu-latest
    steps: []
"#;
        let errs = check_drift_yaml(single, false, None).unwrap();
        assert_eq!(errs, vec!["unpinned runner ubuntu-latest in job a"]);
        assert!(check_drift_yaml(single, true, None).unwrap().is_empty());

        let list = r#"
jobs:
  a:
    runs-on: [self-hosted, ubuntu-latest]
    steps: []
"#;
        let errs = check_drift_yaml(list, false, None).unwrap();
        assert_eq!(errs, vec!["unpinned runner ubuntu-latest in job a"]);
        assert!(check_drift_yaml(list, true, None).unwrap().is_empty());
    }

    #[test]
    fn drift_checks_uses_pins_and_exclusions() {
        let yaml = r#"
jobs:
  reusable:
    uses: Seduce0068/workflows/.github/workflows/lint-gates.yml@af1cd56925f3e9ab13f089aeb163035523cd3f77
  local:
    steps:
      - uses: ./local
      - uses: docker://alpine:3.20
      - uses: actions/checkout@v4
      - uses: actions/setup-node@3d3c42e5aac5ba805825da76410c181273ba90b1
"#;
        let errs = check_drift_yaml(yaml, false, None).unwrap();
        assert_eq!(
            errs,
            vec!["unpinned uses in job local step #2: actions/checkout@v4"]
        );
    }

    #[test]
    fn drift_detects_workflows_sha_drift_when_expected() {
        let expected = "a".repeat(40);
        let other = "b".repeat(40);
        let matching = format!(
            r#"
jobs:
  reusable:
    uses: Seduce0068/workflows/.github/workflows/rust-gates.yml@{expected}
  local:
    steps:
      - uses: actions/checkout@{other}
"#
        );
        assert!(
            check_drift_yaml(&matching, false, Some(&expected))
                .unwrap()
                .is_empty()
        );
        assert!(check_drift_yaml(&matching, false, None).unwrap().is_empty());

        let drifted = format!(
            r#"
jobs:
  reusable:
    uses: Seduce0068/workflows/.github/workflows/rust-gates.yml@{other}
  local:
    steps:
      - uses: Seduce0068/workflows/.github/workflows/lint-gates.yml@{other}
"#
        );
        let errs = check_drift_yaml(&drifted, false, Some(&expected)).unwrap();
        assert_eq!(errs.len(), 2);
        assert!(errs.iter().all(|err| {
            err.contains(&format!("actual={other} expected={expected}"))
                && err.starts_with("Seduce0068/workflows SHA drift in ")
        }));
    }

    #[test]
    fn drift_workflows_directory_scan_covers_all_workflow_files() {
        let root = TempDir::new("scan");
        let wf_dir = root.path().join(".github").join("workflows");
        fs::create_dir_all(wf_dir.join("nested")).unwrap();
        fs::write(
            wf_dir.join("a.yml"),
            "jobs:\n  a:\n    runs-on: ubuntu-24.04\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1\n",
        )
        .unwrap();
        fs::write(
            wf_dir.join("b.yaml"),
            "jobs:\n  b:\n    runs-on: ubuntu-latest\n    steps: []\n",
        )
        .unwrap();
        fs::write(
            wf_dir.join("nested").join("c.yml"),
            "jobs:\n  c:\n    runs-on: ubuntu-latest\n    steps: []\n",
        )
        .unwrap();
        fs::write(wf_dir.join("notes.txt"), "ignored").unwrap();

        let outcome = check_drift_workflows(&wf_dir, false, None)
            .unwrap()
            .unwrap();
        assert_eq!(outcome.workflow_count, 2);
        assert_eq!(outcome.errors.len(), 1);
        assert_eq!(outcome.errors[0].0, ".github/workflows/b.yaml");
        assert!(
            outcome.errors[0]
                .1
                .contains("unpinned runner ubuntu-latest in job b")
        );
        assert!(
            check_drift_workflows(&root.path().join("missing"), false, None)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn drift_directory_reports_invalid_yaml_fail_closed() {
        let root = TempDir::new("invalid");
        let wf_dir = root.path().join(".github").join("workflows");
        fs::create_dir_all(&wf_dir).unwrap();
        fs::write(wf_dir.join("broken.yml"), "jobs: [\n").unwrap();

        let outcome = check_drift_workflows(&wf_dir, false, None)
            .unwrap()
            .unwrap();
        assert_eq!(outcome.errors.len(), 1);
        assert!(outcome.errors[0].1.contains("invalid workflow YAML"));
    }

    #[test]
    fn workflow_path_filter_works() {
        assert!(is_workflow_path(".github/workflows/ci.yml"));
        assert!(is_workflow_path(".github/workflows/ci.yaml"));
        assert!(!is_workflow_path(".github/workflows/sub/ci.yml"));
        assert!(!is_workflow_path("fixtures/ci.yml"));
    }

    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("wf-check-test-{}-{label}-{id}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
