// CLI conformance driver.

use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use super::super::common::{ddb_bin, DdbTestRepo};
use super::args::{
    optional_bool, optional_string, optional_string_list, optional_string_map, require_string,
};
use super::fixture::{Step, StepOp, WorkflowFixture};
use super::outcome::{contract_break, delete_value, read_value, setup_failed_missing};
use super::result::{ConformanceError, ConformanceResult, ConformanceValue, ConformanceWarning};

pub struct CliDriver {
    repo: DdbTestRepo,
}

impl CliDriver {
    pub fn new() -> Self {
        Self {
            repo: DdbTestRepo::init(),
        }
    }

    pub fn run_workflow(&self, fixture: &WorkflowFixture) -> Vec<ConformanceResult> {
        if let Some(failure) = super::setup::check_setup_supported(&fixture.setup) {
            return vec![failure; fixture.steps.len()];
        }
        let timeout = Duration::from_millis(fixture.setup.timeout_ms);
        let mut results: Vec<ConformanceResult> = Vec::new();
        for step in &fixture.steps {
            let resolved_step = super::step_refs::resolve_step(step, &results);
            results.push(self.run_step(&resolved_step, timeout));
        }
        results
    }

    fn run_step(&self, step: &Step, timeout: Duration) -> ConformanceResult {
        let args = match build_args(step, self.repo.path()) {
            Ok(args) => args,
            Err(missing) => return setup_failed_missing(missing),
        };

        let output = match run_ddb(self.repo.path(), &args, timeout) {
            Ok(out) => out,
            Err(RunError::Timeout) => {
                return ConformanceResult::SetupFailed {
                    reason: "timeout exceeded".into(),
                };
            }
            Err(RunError::Spawn(msg)) => {
                return ConformanceResult::SetupFailed { reason: msg };
            }
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let exit_code = output.status.code().unwrap_or(-1);
            let mut context = serde_json::Map::new();
            context.insert("exit_code".into(), serde_json::Value::from(exit_code));
            return ConformanceResult::Err(ConformanceError {
                code: "CLI_ERROR".into(),
                message: stderr,
                context,
            });
        }

        ok_outcome(step, &output).unwrap_or_else(|broken| broken)
    }
}

impl Default for CliDriver {
    fn default() -> Self {
        Self::new()
    }
}

/// Map the output of a successful `ddb` run. The `Err` side is a finished
/// result too: output that breaks the CLI's documented shape.
fn ok_outcome(
    step: &Step,
    output: &std::process::Output,
) -> Result<ConformanceResult, ConformanceResult> {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let (value, warnings) = match step.op {
        StepOp::ReadDoogat => (
            parse_read_stdout(&step.args, &output.stdout)?,
            parse_cli_warnings(&String::from_utf8_lossy(&output.stderr))?,
        ),
        StepOp::DeleteDoogat => {
            let warnings = parse_cli_warnings(&String::from_utf8_lossy(&output.stderr))?;
            (delete_value(broken_backlink_ids(&warnings)?), warnings)
        }
        StepOp::CreateDoogat
        | StepOp::ListDoogats
        | StepOp::Search
        // `schema apply` prints "no changes" on a no-op or one line per
        // planned op ("<kind> <table> destructive=<bool> -- ... -- ...",
        // ddb-cli/src/commands/schema.rs), carrying this driver's half
        // of the applied/op-kind parity the GraphQL driver's `applied`/
        // `ops` fields now carry too (PRD 00184 task 7, BLAKE/BOB).
        | StepOp::SchemaApply => (ConformanceValue::String(stdout), vec![]),
        StepOp::UpdateDoogat | StepOp::ExecuteSql => (ConformanceValue::Null, vec![]),
    };
    Ok(ConformanceResult::Ok { value, warnings })
}

/// `ddb read` prints the stored file; parse it untrimmed, with the parser the
/// server's read uses, so the body compares byte for byte.
fn parse_read_stdout(
    args: &serde_json::Value,
    stdout: &[u8],
) -> Result<ConformanceValue, ConformanceResult> {
    let id = require_string(args, "id").map_err(setup_failed_missing)?;
    let content = std::str::from_utf8(stdout)
        .map_err(|e| contract_break(format!("ddb read printed invalid UTF-8: {e}")))?;
    let doogat = ddb_core::parser::parse(content, &format!("ddb/{id}.md"))
        .map_err(|e| contract_break(format!("ddb read printed an unparsable doogat: {e}")))?;
    Ok(read_value(
        doogat.meta.id.map(|id| id.0).unwrap_or_default(),
        doogat.meta.title.unwrap_or_default(),
        doogat.meta.doogat_type,
        doogat.body,
    ))
}

/// Decode the `warning: CODE: MESSAGE` lines of a CLI stderr. Lines without
/// the `warning: ` prefix (tracing output) are not warnings.
pub fn parse_cli_warnings(stderr: &str) -> Result<Vec<ConformanceWarning>, ConformanceResult> {
    stderr
        .lines()
        .filter_map(|line| line.strip_prefix("warning: "))
        .map(|warning| {
            let (code, message) = warning
                .split_once(": ")
                .filter(|(code, _)| is_warning_code(code))
                .ok_or_else(|| contract_break(format!("CLI warning without a code: {warning}")))?;
            Ok(ConformanceWarning {
                code: code.to_string(),
                message: message.to_string(),
                fields: serde_json::Map::new(),
            })
        })
        .collect()
}

fn is_warning_code(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// The source ids in the `BROKEN_BACKLINK` messages, the only place the CLI
/// reports them: "SOURCE_ID (SOURCE_PATH) still references the deleted doogat".
pub fn broken_backlink_ids(
    warnings: &[ConformanceWarning],
) -> Result<Vec<String>, ConformanceResult> {
    warnings
        .iter()
        .filter(|warning| warning.code == "BROKEN_BACKLINK")
        .map(|warning| {
            warning
                .message
                .strip_suffix(") still references the deleted doogat")
                .and_then(|source| source.split_once(" ("))
                .map(|(id, _)| id.to_string())
                .ok_or_else(|| {
                    contract_break(format!(
                        "BROKEN_BACKLINK message names no source: {}",
                        warning.message
                    ))
                })
        })
        .collect()
}

fn build_args(step: &Step, repo_path: &std::path::Path) -> Result<Vec<String>, &'static str> {
    match step.op {
        StepOp::CreateDoogat => {
            let title = require_string(&step.args, "title")?;
            let body = optional_string(&step.args, "body").unwrap_or_default();
            let mut args = vec![
                "create".into(),
                "--title".into(),
                title,
                "--body".into(),
                body,
            ];
            if let Some(tags) = optional_string_list(&step.args, "tags")? {
                args.extend(["--tags".into(), tags.join(",")]);
            }
            if let Some(doogat_type) = optional_string(&step.args, "type") {
                args.extend(["--type".into(), doogat_type]);
            }
            for (key, value) in optional_string_map(&step.args, "fields")?.unwrap_or_default() {
                args.extend(["--set".into(), format!("{key}={value}")]);
            }
            Ok(args)
        }
        StepOp::ReadDoogat => {
            let id = require_string(&step.args, "id")?;
            Ok(vec!["read".into(), id])
        }
        StepOp::UpdateDoogat => {
            let id = require_string(&step.args, "id")?;
            let title = require_string(&step.args, "title")?;
            Ok(vec!["update".into(), id, "--title".into(), title])
        }
        StepOp::DeleteDoogat => {
            let id = require_string(&step.args, "id")?;
            Ok(vec!["delete".into(), id])
        }
        StepOp::ListDoogats => Ok(vec!["query".into(), "SELECT id, title FROM doogats".into()]),
        StepOp::Search => {
            let query = require_string(&step.args, "query")?;
            let mut args = vec!["search".into(), query];
            for doogat_type in optional_string_list(&step.args, "types")?.unwrap_or_default() {
                args.extend(["--type".into(), doogat_type]);
            }
            if let Some(tag) = optional_string(&step.args, "tag") {
                args.extend(["--tag".into(), tag]);
            }
            Ok(args)
        }
        StepOp::ExecuteSql => {
            let sql = require_string(&step.args, "sql")?;
            Ok(vec!["query".into(), sql])
        }
        StepOp::SchemaApply => {
            let schema = require_string(&step.args, "schema")?;
            let path = repo_path.join("conformance_schema_apply.yaml");
            std::fs::write(&path, schema).map_err(|_| "schema")?;
            let mut args = vec![
                "schema".into(),
                "apply".into(),
                path.to_string_lossy().into_owned(),
            ];
            if optional_bool(&step.args, "dry_run") {
                args.push("--dry-run".into());
            }
            if optional_bool(&step.args, "allow_destructive") {
                args.push("--allow-destructive".into());
            }
            Ok(args)
        }
    }
}

enum RunError {
    Timeout,
    Spawn(String),
}

fn run_ddb(
    repo: &std::path::Path,
    args: &[String],
    timeout: Duration,
) -> Result<std::process::Output, RunError> {
    let mut child = std::process::Command::new(ddb_bin())
        .arg("--repo")
        .arg(repo)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| RunError::Spawn(format!("spawn failed: {e}")))?;

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                return child
                    .wait_with_output()
                    .map_err(|e| RunError::Spawn(format!("wait failed: {e}")));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunError::Timeout);
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(RunError::Spawn(format!("try_wait failed: {e}"))),
        }
    }
}
