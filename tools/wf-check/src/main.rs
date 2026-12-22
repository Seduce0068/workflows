#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use serde::Deserialize;
use serde_yaml_ng::{Deserializer, Value as YamlValue};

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

fn is_sha_pinned(uses_val: &str) -> bool {
    let Some((name, ref_part)) = uses_val.rsplit_once('@') else {
        return false;
    };
    !name.is_empty()
        && !name.contains('@')
        && ref_part.len() == 40
        && ref_part
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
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
            && !job_uses.starts_with("./")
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
                    && !step_uses.starts_with("./")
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
        match fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| check_syntax_text(&ext, &t)) {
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
    if args.len() != 3 {
        eprintln!("usage: wf-check <syntax|sha-pin> <git-range-spec>");
        return ExitCode::from(2);
    }
    match args[1].as_str() {
        "syntax" => run_syntax(&args[2]),
        "sha-pin" => run_sha_pin(&args[2]),
        other => {
            eprintln!("unknown subcommand: {other} (expected 'syntax' or 'sha-pin')");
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
    fn workflow_path_filter_works() {
        assert!(is_workflow_path(".github/workflows/ci.yml"));
        assert!(is_workflow_path(".github/workflows/ci.yaml"));
        assert!(!is_workflow_path(".github/workflows/sub/ci.yml"));
        assert!(!is_workflow_path("fixtures/ci.yml"));
    }
}
