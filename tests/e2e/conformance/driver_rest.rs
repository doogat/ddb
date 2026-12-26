use std::time::Duration;

use reqwest::blocking::RequestBuilder;
use reqwest::Method;

use super::super::common::{DdbTestRepo, ServerGuard};
use super::args::{optional_bool, optional_string, optional_string_list, require_string};
use super::fixture::{Step, StepOp, WorkflowFixture};
use super::outcome::{
    contract_break, delete_value_from_json, read_value_from_json, request_error,
    schema_apply_value_from_json, setup_failed_missing, warnings_from_json,
};
use super::result::{ConformanceError, ConformanceResult, ConformanceValue};

pub struct RestDriver {
    repo: DdbTestRepo,
    server: ServerGuard,
}

/// A step's result; the `Err` side is a finished result too, so a step can
/// stop early with `?`.
type StepResult = Result<ConformanceResult, ConformanceResult>;

impl RestDriver {
    pub fn new() -> Self {
        let repo = DdbTestRepo::init();
        let server = ServerGuard::start(&repo);
        Self { repo, server }
    }

    /// Test-only: kill the underlying server so subsequent `run_workflow`
    /// calls hit transport errors and return `ConformanceResult::SetupFailed`.
    pub fn kill_server_for_test(&mut self) {
        self.server.kill();
        std::thread::sleep(Duration::from_millis(50));
    }

    /// Test-only: the repo work tree the server writes to, so tests can read
    /// a doogat's stored frontmatter directly.
    pub fn repo_path(&self) -> &std::path::Path {
        self.repo.path()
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
        let result = match step.op {
            StepOp::CreateDoogat => self.run_create(&step.args, timeout),
            StepOp::ReadDoogat => self.run_read(&step.args, timeout),
            StepOp::UpdateDoogat => self.run_update(&step.args, timeout),
            StepOp::DeleteDoogat => self.run_delete(&step.args, timeout),
            StepOp::ListDoogats => self.run_list(timeout),
            StepOp::Search => self.run_search(&step.args, timeout),
            StepOp::ExecuteSql => Ok(ConformanceResult::Unsupported {
                reason: "REST has no route that executes SQL".into(),
            }),
            StepOp::SchemaApply => self.run_schema_apply(&step.args, timeout),
        };
        result.unwrap_or_else(|failure| failure)
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.server
            .rest_client()
            .request(method, self.server.rest_url(path))
            .header("Authorization", format!("Bearer {}", self.server.token))
    }

    fn run_create(&self, args: &serde_json::Value, timeout: Duration) -> StepResult {
        let request = self
            .request(Method::POST, "/doogats")
            .json(&create_body(args)?);
        let response = send(request, 201, timeout)?;
        let id = response["data"]["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| contract_break("POST /doogats returned no data.id"))?;
        Ok(ConformanceResult::Ok {
            value: ConformanceValue::String(id.to_string()),
            warnings: warnings_from_json(&response["warnings"])?,
        })
    }

    fn run_read(&self, args: &serde_json::Value, timeout: Duration) -> StepResult {
        let id = require_string(args, "id").map_err(setup_failed_missing)?;
        let request = self.request(Method::GET, &format!("/doogats/{id}"));
        let response = send(request, 200, timeout)?;
        Ok(ConformanceResult::Ok {
            value: read_value_from_json(&response["data"])?,
            warnings: warnings_from_json(&response["warnings"])?,
        })
    }

    fn run_update(&self, args: &serde_json::Value, timeout: Duration) -> StepResult {
        let id = require_string(args, "id").map_err(setup_failed_missing)?;
        let title = require_string(args, "title").map_err(setup_failed_missing)?;
        let request = self
            .request(Method::PUT, &format!("/doogats/{id}"))
            .json(&serde_json::json!({ "title": title }));
        let response = send(request, 200, timeout)?;
        Ok(ConformanceResult::Ok {
            value: ConformanceValue::Null,
            warnings: warnings_from_json(&response["warnings"])?,
        })
    }

    fn run_delete(&self, args: &serde_json::Value, timeout: Duration) -> StepResult {
        let id = require_string(args, "id").map_err(setup_failed_missing)?;
        let request = self.request(Method::DELETE, &format!("/doogats/{id}"));
        let response = send(request, 200, timeout)?;
        Ok(ConformanceResult::Ok {
            value: delete_value_from_json(&response["data"]["broken_backlinks"], "source_id")?,
            warnings: warnings_from_json(&response["warnings"])?,
        })
    }

    /// The plain list envelope is `data` + `pagination`; it has no `warnings`.
    fn run_list(&self, timeout: Duration) -> StepResult {
        let response = send(self.request(Method::GET, "/doogats"), 200, timeout)?;
        Ok(ConformanceResult::Ok {
            value: data_text(&response)?,
            warnings: vec![],
        })
    }

    fn run_search(&self, args: &serde_json::Value, timeout: Duration) -> StepResult {
        let query = require_string(args, "query").map_err(setup_failed_missing)?;
        let mut params = vec![("q", query)];
        // The route takes one `type` value, which it searches as a one-item
        // `types` list. Any other list length has no REST spelling.
        if let Some(types) = optional_string_list(args, "types").map_err(setup_failed_missing)? {
            let [doogat_type] = types.as_slice() else {
                return Ok(ConformanceResult::Unsupported {
                    reason: format!("REST search takes exactly one type, got {types:?}"),
                });
            };
            params.push(("type", doogat_type.clone()));
        }
        if let Some(tag) = optional_string(args, "tag") {
            params.push(("tag", tag));
        }
        let request = self.request(Method::GET, "/doogats").query(&params);
        let response = send(request, 200, timeout)?;
        Ok(ConformanceResult::Ok {
            value: data_text(&response)?,
            warnings: warnings_from_json(&response["warnings"])?,
        })
    }

    fn run_schema_apply(&self, args: &serde_json::Value, timeout: Duration) -> StepResult {
        let schema = require_string(args, "schema").map_err(setup_failed_missing)?;
        let request = self
            .request(Method::POST, "/schema/apply")
            .json(&serde_json::json!({
                "schema": schema,
                "dryRun": optional_bool(args, "dry_run"),
                "allowDestructive": optional_bool(args, "allow_destructive"),
            }));
        let response = send(request, 200, timeout)?;
        Ok(ConformanceResult::Ok {
            value: schema_apply_value_from_json(&response["data"])?,
            warnings: warnings_from_json(&response["warnings"])?,
        })
    }
}

impl Default for RestDriver {
    fn default() -> Self {
        Self::new()
    }
}

/// Send a request and return the JSON body of the expected success status.
///
/// Transport failures (timeout, connection error, a body that is not JSON)
/// are `SetupFailed`, as in `GraphqlDriver`; a non-2xx status is an `Err`
/// built from the REST error body.
fn send(
    request: RequestBuilder,
    expected_status: u16,
    timeout: Duration,
) -> Result<serde_json::Value, ConformanceResult> {
    let response = request
        .timeout(timeout)
        .send()
        .map_err(|e| request_error("rest", "request failed", &e, timeout))?;
    let status = response.status();
    let body: serde_json::Value = response.json().map_err(|e| {
        let stage = format!("response (status {status}) not valid json");
        request_error("rest", &stage, &e, timeout)
    })?;
    if !status.is_success() {
        return Err(rest_err(status.as_u16(), &body));
    }
    if status.as_u16() != expected_status {
        return Err(contract_break(format!(
            "expected status {expected_status}, got {status}"
        )));
    }
    Ok(body)
}

/// Map the REST `ErrorBody` (`error` = stable code, `message`) to an `Err`.
fn rest_err(status: u16, body: &serde_json::Value) -> ConformanceResult {
    let (Some(code), Some(message)) = (body["error"].as_str(), body["message"].as_str()) else {
        return contract_break(format!(
            "status {status} without an error/message body: {body}"
        ));
    };
    ConformanceResult::Err(ConformanceError {
        code: code.to_string(),
        message: message.to_string(),
        context: serde_json::Map::from_iter([("status".to_string(), status.into())]),
    })
}

fn create_body(args: &serde_json::Value) -> Result<serde_json::Value, ConformanceResult> {
    let title = require_string(args, "title").map_err(setup_failed_missing)?;
    let mut body = serde_json::Map::new();
    body.insert("title".into(), title.into());
    body.insert(
        "body".into(),
        optional_string(args, "body").unwrap_or_default().into(),
    );
    if let Some(tags) = optional_string_list(args, "tags").map_err(setup_failed_missing)? {
        body.insert("tags".into(), tags.into());
    }
    if let Some(doogat_type) = optional_string(args, "type") {
        body.insert("type".into(), doogat_type.into());
    }
    // Forward the fixture's object as-is so native booleans/numbers reach the
    // server unchanged.
    match args.get("fields") {
        None | Some(serde_json::Value::Null) => {}
        Some(fields @ serde_json::Value::Object(_)) => {
            body.insert("fields".into(), fields.clone());
        }
        Some(_) => return Err(setup_failed_missing("fields")),
    }
    Ok(body.into())
}

/// The JSON text of the envelope's `data` array (list and search).
fn data_text(response: &serde_json::Value) -> Result<ConformanceValue, ConformanceResult> {
    let data = &response["data"];
    if !data.is_array() {
        return Err(contract_break(format!("`data` is not an array: {data}")));
    }
    Ok(ConformanceValue::String(data.to_string()))
}
