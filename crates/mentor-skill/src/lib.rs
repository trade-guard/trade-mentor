use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use mentor_core::{MentorError, MentorResult, UserId, utc_now};
use mentor_market::IndicatorKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanUniverse {
    WatchlistOnly,
    ThemePool,
    FullMarket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExecutionMode {
    Manual,
    Agent,
    Scheduled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStrategy {
    pub name: String,
    pub description: String,
    pub primary_steps: Vec<String>,
    pub fallback_steps: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEvalCase {
    pub case_id: Uuid,
    pub title: String,
    pub input: Value,
    pub expected_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledSkillSpec {
    pub required_indicators: Vec<IndicatorKind>,
    pub timeframe: Option<String>,
    pub trigger_summary: String,
    pub scan_universe: ScanUniverse,
    pub trigger_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDefinition {
    pub skill_id: Uuid,
    pub user_id: UserId,
    pub name: String,
    pub prompt: String,
    pub workflow_steps: Vec<String>,
    pub allowed_tools: Vec<String>,
    pub output_schema: Value,
    pub risk_policy: String,
    pub eval_cases: Vec<SkillEvalCase>,
    pub compiled_spec: Option<CompiledSkillSpec>,
    pub workflow_strategy: WorkflowStrategy,
    pub default_execution_mode: ExecutionMode,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SkillDraftStatus {
    Draft,
    Published,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDraft {
    pub draft_id: Uuid,
    pub user_id: UserId,
    pub name: String,
    pub prompt: String,
    pub workflow_steps: Vec<String>,
    pub allowed_tools: Vec<String>,
    pub output_schema: Value,
    pub risk_policy: String,
    pub eval_cases: Vec<SkillEvalCase>,
    pub workflow_strategy: WorkflowStrategy,
    pub default_execution_mode: ExecutionMode,
    pub status: SkillDraftStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSkillDraftRequest {
    pub user_id: UserId,
    pub name: String,
    pub prompt: String,
    pub workflow_steps: Vec<String>,
    pub allowed_tools: Option<Vec<String>>,
    pub output_schema: Option<Value>,
    pub risk_policy: Option<String>,
    pub eval_cases: Option<Vec<SkillEvalCase>>,
    pub workflow_strategy: Option<WorkflowStrategy>,
    pub default_execution_mode: Option<ExecutionMode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSkillDraftRequest {
    pub name: Option<String>,
    pub prompt: Option<String>,
    pub workflow_steps: Option<Vec<String>>,
    pub allowed_tools: Option<Vec<String>>,
    pub output_schema: Option<Value>,
    pub risk_policy: Option<String>,
    pub eval_cases: Option<Vec<SkillEvalCase>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRunResult {
    pub run_id: Uuid,
    pub skill_id: Uuid,
    pub summary: String,
    pub trigger_summary: String,
    pub matched_indicators: Vec<IndicatorKind>,
    pub execution_mode: ExecutionMode,
    pub workflow_strategy: WorkflowStrategy,
    pub trigger_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillCaseEvaluation {
    pub case_id: Uuid,
    pub title: String,
    pub expected_summary: String,
    pub actual_summary: String,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEvaluationReport {
    pub skill_id: Uuid,
    pub total_cases: usize,
    pub passed_cases: usize,
    pub cases: Vec<SkillCaseEvaluation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRunHistory {
    pub run_id: Uuid,
    pub skill_id: Uuid,
    pub execution_mode: ExecutionMode,
    pub workflow_strategy: WorkflowStrategy,
    pub executed_by: String,
    pub summary: String,
    pub success: bool,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRunContext {
    pub execution_mode: ExecutionMode,
    pub executed_by: String,
}

#[derive(Debug, Default)]
struct SkillRepository {
    drafts: HashMap<Uuid, SkillDraft>,
    definitions: HashMap<Uuid, SkillDefinition>,
    histories: HashMap<Uuid, Vec<SkillRunHistory>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillRepositorySnapshot {
    pub drafts: Vec<SkillDraft>,
    pub definitions: Vec<SkillDefinition>,
    pub histories: Vec<(Uuid, Vec<SkillRunHistory>)>,
}

#[derive(Debug, Clone, Default)]
pub struct SkillService {
    repo: Arc<RwLock<SkillRepository>>,
}

impl SkillService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_draft(&self, request: CreateSkillDraftRequest) -> MentorResult<SkillDraft> {
        if request.name.trim().is_empty() {
            return Err(MentorError::InvalidInput(
                "skill name cannot be empty".into(),
            ));
        }
        if request.prompt.trim().is_empty() {
            return Err(MentorError::InvalidInput(
                "skill prompt cannot be empty".into(),
            ));
        }

        let now = utc_now();
        let compiled = compile_prompt(&request.prompt);
        let draft_strategy = request
            .workflow_strategy
            .clone()
            .unwrap_or_else(|| default_workflow_strategy(&request.workflow_steps));
        let draft_mode = request
            .default_execution_mode
            .unwrap_or(ExecutionMode::Manual);
        let draft = SkillDraft {
            draft_id: Uuid::new_v4(),
            user_id: request.user_id,
            name: request.name,
            prompt: request.prompt,
            workflow_steps: request.workflow_steps,
            allowed_tools: request
                .allowed_tools
                .unwrap_or_else(|| default_allowed_tools(&compiled)),
            output_schema: request.output_schema.unwrap_or_else(default_output_schema),
            risk_policy: request
                .risk_policy
                .unwrap_or_else(|| "STRICT_COACHING".into()),
            eval_cases: request.eval_cases.unwrap_or_default(),
            workflow_strategy: draft_strategy.clone(),
            default_execution_mode: draft_mode,
            status: SkillDraftStatus::Draft,
            created_at: now,
            updated_at: now,
        };

        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        repo.drafts.insert(draft.draft_id, draft.clone());
        Ok(draft)
    }

    pub fn update_draft(
        &self,
        draft_id: Uuid,
        request: UpdateSkillDraftRequest,
    ) -> MentorResult<SkillDraft> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        let draft = repo
            .drafts
            .get_mut(&draft_id)
            .ok_or_else(|| MentorError::NotFound(format!("draft {draft_id}")))?;

        if let Some(name) = request.name {
            if name.trim().is_empty() {
                return Err(MentorError::InvalidInput(
                    "skill name cannot be empty".into(),
                ));
            }
            draft.name = name;
        }
        if let Some(prompt) = request.prompt {
            if prompt.trim().is_empty() {
                return Err(MentorError::InvalidInput(
                    "skill prompt cannot be empty".into(),
                ));
            }
            draft.prompt = prompt;
        }
        if let Some(workflow_steps) = request.workflow_steps {
            draft.workflow_steps = workflow_steps;
        }
        if let Some(allowed_tools) = request.allowed_tools {
            draft.allowed_tools = allowed_tools;
        }
        if let Some(output_schema) = request.output_schema {
            draft.output_schema = output_schema;
        }
        if let Some(risk_policy) = request.risk_policy {
            draft.risk_policy = risk_policy;
        }
        if let Some(eval_cases) = request.eval_cases {
            draft.eval_cases = eval_cases;
        }
        draft.updated_at = utc_now();
        Ok(draft.clone())
    }

    pub fn publish_draft(&self, draft_id: Uuid) -> MentorResult<SkillDefinition> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        let draft = repo
            .drafts
            .get_mut(&draft_id)
            .ok_or_else(|| MentorError::NotFound(format!("draft {draft_id}")))?;

        let compiled = compile_prompt(&draft.prompt);
        let definition = SkillDefinition {
            skill_id: Uuid::new_v4(),
            user_id: draft.user_id.clone(),
            name: draft.name.clone(),
            prompt: draft.prompt.clone(),
            workflow_steps: draft.workflow_steps.clone(),
            allowed_tools: if draft.allowed_tools.is_empty() {
                default_allowed_tools(&compiled)
            } else {
                draft.allowed_tools.clone()
            },
            output_schema: draft.output_schema.clone(),
            risk_policy: draft.risk_policy.clone(),
            eval_cases: draft.eval_cases.clone(),
            compiled_spec: Some(compiled),
            workflow_strategy: draft.workflow_strategy.clone(),
            default_execution_mode: draft.default_execution_mode,
            created_at: utc_now(),
        };

        draft.status = SkillDraftStatus::Published;
        draft.updated_at = utc_now();
        repo.definitions
            .insert(definition.skill_id, definition.clone());
        Ok(definition)
    }

    pub fn get_definition(&self, skill_id: Uuid) -> MentorResult<SkillDefinition> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        repo.definitions
            .get(&skill_id)
            .cloned()
            .ok_or_else(|| MentorError::NotFound(format!("skill {skill_id}")))
    }

    pub fn list_definitions(&self, user_id: &UserId) -> MentorResult<Vec<SkillDefinition>> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        let mut rows = repo
            .definitions
            .values()
            .filter(|definition| definition.user_id == *user_id)
            .cloned()
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| right.created_at.cmp(&left.created_at));
        Ok(rows)
    }

    pub fn evaluate_definition(&self, skill_id: Uuid) -> MentorResult<SkillEvaluationReport> {
        let definition = self.get_definition(skill_id)?;
        let mut cases = Vec::with_capacity(definition.eval_cases.len());
        for case in &definition.eval_cases {
            let run = simulate_run(
                &definition,
                case.input.clone(),
                &SkillRunContext {
                    execution_mode: ExecutionMode::Manual,
                    executed_by: "evaluation".into(),
                },
            )?;
            let expected = case.expected_summary.to_lowercase();
            let actual = run.summary.to_lowercase();
            let passed = actual.contains(&expected);
            cases.push(SkillCaseEvaluation {
                case_id: case.case_id,
                title: case.title.clone(),
                expected_summary: case.expected_summary.clone(),
                actual_summary: run.summary,
                passed,
            });
        }

        let passed_cases = cases.iter().filter(|case| case.passed).count();
        Ok(SkillEvaluationReport {
            skill_id,
            total_cases: cases.len(),
            passed_cases,
            cases,
        })
    }

    pub fn run_definition(&self, skill_id: Uuid, input: Value) -> MentorResult<SkillRunResult> {
        self.run_definition_with_context(
            skill_id,
            input,
            SkillRunContext {
                execution_mode: ExecutionMode::Manual,
                executed_by: "system".into(),
            },
        )
    }

    pub fn run_definition_with_context(
        &self,
        skill_id: Uuid,
        input: Value,
        context: SkillRunContext,
    ) -> MentorResult<SkillRunResult> {
        let definition = self.get_definition(skill_id)?;
        let result = simulate_run(&definition, input, &context)?;

        let history_entry = SkillRunHistory {
            run_id: result.run_id,
            skill_id,
            execution_mode: result.execution_mode.clone(),
            workflow_strategy: result.workflow_strategy.clone(),
            executed_by: context.executed_by.clone(),
            summary: result.summary.clone(),
            success: true,
            recorded_at: utc_now(),
        };

        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        repo.histories
            .entry(skill_id)
            .or_default()
            .push(history_entry);

        Ok(result)
    }

    pub fn list_run_history(&self, skill_id: Uuid) -> MentorResult<Vec<SkillRunHistory>> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        let mut rows = repo.histories.get(&skill_id).cloned().unwrap_or_default();
        rows.sort_by(|left, right| right.recorded_at.cmp(&left.recorded_at));
        Ok(rows)
    }

    pub fn export_snapshot(&self) -> MentorResult<SkillRepositorySnapshot> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        Ok(SkillRepositorySnapshot {
            drafts: repo.drafts.values().cloned().collect(),
            definitions: repo.definitions.values().cloned().collect(),
            histories: repo.histories.clone().into_iter().collect(),
        })
    }

    pub fn import_snapshot(&self, snapshot: SkillRepositorySnapshot) -> MentorResult<()> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("skill repository lock poisoned".into()))?;
        repo.drafts = snapshot
            .drafts
            .into_iter()
            .map(|draft| (draft.draft_id, draft))
            .collect();
        repo.definitions = snapshot
            .definitions
            .into_iter()
            .map(|definition| (definition.skill_id, definition))
            .collect();
        repo.histories = snapshot.histories.into_iter().collect();
        Ok(())
    }
}

pub fn compile_prompt(prompt: &str) -> CompiledSkillSpec {
    let normalized = prompt.to_lowercase();
    let mut required_indicators = Vec::new();

    if normalized.contains("ma20") || normalized.contains("ma 20") {
        required_indicators.push(IndicatorKind::Ma20);
    }
    if normalized.contains("macd") {
        required_indicators.push(IndicatorKind::Macd);
    }
    if normalized.contains("rsi") {
        required_indicators.push(IndicatorKind::Rsi);
    }
    if normalized.contains("volume") || normalized.contains("成交量") {
        required_indicators.push(IndicatorKind::VolumeSpike);
    }
    if required_indicators.is_empty() {
        required_indicators.push(IndicatorKind::Ma20);
    }

    let trigger_summary = identify_trigger_summary(&normalized);
    let trigger_hint = generate_trigger_hint(&normalized);

    let timeframe =
        if normalized.contains("日线") || normalized.contains("daily") || normalized.contains("1d")
        {
            Some("1d".to_owned())
        } else if normalized.contains("4h") || normalized.contains("4小时") {
            Some("4h".to_owned())
        } else if normalized.contains("1h") || normalized.contains("小时") {
            Some("1h".to_owned())
        } else {
            None
        };

    let scan_universe = if normalized.contains("全市场") || normalized.contains("full market") {
        ScanUniverse::FullMarket
    } else if normalized.contains("主题") || normalized.contains("theme") {
        ScanUniverse::ThemePool
    } else {
        ScanUniverse::WatchlistOnly
    };

    CompiledSkillSpec {
        required_indicators,
        timeframe,
        trigger_summary,
        scan_universe,
        trigger_hint,
    }
}

fn identify_trigger_summary(normalized: &str) -> String {
    if normalized.contains("macd")
        && (normalized.contains("golden cross") || normalized.contains("金叉"))
    {
        "macd golden cross signal".into()
    } else if normalized.contains("ma20") || normalized.contains("ma 20") {
        "price touches ma20".into()
    } else if normalized.contains("rsi") {
        "rsi threshold signal".into()
    } else {
        "custom prompt trigger".into()
    }
}

fn generate_trigger_hint(normalized: &str) -> String {
    if normalized.contains("macd") {
        "Follow MACD crossover and wait for consolidation".into()
    } else if normalized.contains("ma20") {
        "Watch for MA20 touch with volume pickup".into()
    } else if normalized.contains("rsi") {
        "RSI pullback below 30 could warm up".into()
    } else {
        "Use custom prompt cues for confirmation".into()
    }
}

fn default_workflow_strategy(steps: &[String]) -> WorkflowStrategy {
    let primary_steps = steps.to_vec();
    let fallback_steps = vec![
        "review watchlist context".into(),
        "validate risk policy".into(),
        "prepare challenge card".into(),
    ];
    WorkflowStrategy {
        name: primary_steps.first().unwrap_or(&"default".into()).clone(),
        description: "Standard skill execution workflow".into(),
        primary_steps,
        fallback_steps,
        created_at: utc_now(),
    }
}

fn simulate_run(
    definition: &SkillDefinition,
    input: Value,
    context: &SkillRunContext,
) -> MentorResult<SkillRunResult> {
    let compiled = definition
        .compiled_spec
        .clone()
        .ok_or_else(|| MentorError::InvalidInput("compiled skill spec is missing".into()))?;

    let symbol = input
        .get("symbol")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| "UNKNOWN".to_owned());

    Ok(SkillRunResult {
        run_id: Uuid::new_v4(),
        skill_id: definition.skill_id,
        summary: format!(
            "{} matched on {} with {}",
            definition.name, symbol, compiled.trigger_summary
        ),
        trigger_summary: compiled.trigger_summary.clone(),
        matched_indicators: compiled.required_indicators.clone(),
        execution_mode: context.execution_mode.clone(),
        workflow_strategy: definition.workflow_strategy.clone(),
        trigger_hint: compiled.trigger_hint.clone(),
    })
}

fn default_allowed_tools(compiled: &CompiledSkillSpec) -> Vec<String> {
    let mut tools = vec![
        "watchlist.load".to_owned(),
        "market.quote.latest".to_owned(),
        "market.kline.batch".to_owned(),
    ];

    if compiled
        .required_indicators
        .iter()
        .any(|indicator| matches!(indicator, IndicatorKind::Macd | IndicatorKind::Ma20))
    {
        tools.push("market.indicator.scan".to_owned());
    }
    tools
}

fn default_output_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "required": ["summary", "trigger_summary", "symbol"],
        "properties": {
            "summary": { "type": "string" },
            "trigger_summary": { "type": "string" },
            "symbol": { "type": "string" }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{ExecutionMode, SkillRunContext};
    use serde_json::json;

    fn make_request(prompt: &str) -> CreateSkillDraftRequest {
        CreateSkillDraftRequest {
            user_id: UserId("user-1".to_owned()),
            name: "My Skill".to_owned(),
            prompt: prompt.to_owned(),
            workflow_steps: vec!["load watchlist".to_owned(), "scan".to_owned()],
            allowed_tools: None,
            output_schema: None,
            risk_policy: None,
            eval_cases: None,
            workflow_strategy: None,
            default_execution_mode: None,
        }
    }

    #[test]
    fn compile_prompt_detects_ma20() {
        let compiled = compile_prompt("NVDA 到 MA20 提醒我，日线");
        assert!(
            compiled
                .required_indicators
                .iter()
                .any(|kind| matches!(kind, IndicatorKind::Ma20))
        );
        assert_eq!(compiled.timeframe.as_deref(), Some("1d"));
        assert_eq!(compiled.trigger_summary, "price touches ma20");
    }

    #[test]
    fn compile_prompt_detects_macd_golden_cross() {
        let compiled = compile_prompt("新建剧本：MACD 金叉提醒我");
        assert!(
            compiled
                .required_indicators
                .iter()
                .any(|kind| matches!(kind, IndicatorKind::Macd))
        );
        assert_eq!(compiled.trigger_summary, "macd golden cross signal");
    }

    #[test]
    fn create_publish_and_run_skill_definition() {
        let service = SkillService::new();
        let draft = service
            .create_draft(make_request("MACD 金叉提醒我，只扫自选股"))
            .expect("draft should be created");
        let definition = service
            .publish_draft(draft.draft_id)
            .expect("publish should work");

        assert!(definition.compiled_spec.is_some());
        let run = service
            .run_definition(definition.skill_id, json!({"symbol": "NVDA"}))
            .expect("run should work");
        assert!(run.summary.contains("NVDA"));
    }

    #[test]
    fn evaluate_skill_eval_cases_returns_pass_fail() {
        let service = SkillService::new();
        let eval_case = SkillEvalCase {
            case_id: Uuid::new_v4(),
            title: "macd case".to_owned(),
            input: json!({"symbol": "TSLA"}),
            expected_summary: "macd golden cross signal".to_owned(),
        };
        let draft = service
            .create_draft(CreateSkillDraftRequest {
                eval_cases: Some(vec![eval_case]),
                ..make_request("MACD 金叉提醒我")
            })
            .expect("draft should be created");

        let definition = service
            .publish_draft(draft.draft_id)
            .expect("publish should work");
        let report = service
            .evaluate_definition(definition.skill_id)
            .expect("evaluation should work");

        assert_eq!(report.total_cases, 1);
        assert_eq!(report.passed_cases, 1);
    }

    #[test]
    fn trigger_hint_includes_template_hint() {
        let compiled = compile_prompt("MACD 金叉提醒我，日线");
        assert_eq!(
            compiled.trigger_hint,
            "Follow MACD crossover and wait for consolidation"
        );
    }

    #[test]
    fn run_history_records_agent_mode_execution() {
        let service = SkillService::new();
        let draft = service
            .create_draft(make_request("MACD 金叉提醒我"))
            .unwrap();
        let definition = service.publish_draft(draft.draft_id).unwrap();
        let context = SkillRunContext {
            execution_mode: ExecutionMode::Agent,
            executed_by: "agent-coordinator".into(),
        };
        let run = service
            .run_definition_with_context(
                definition.skill_id,
                json!({"symbol": "TSLA"}),
                context.clone(),
            )
            .unwrap();
        assert_eq!(run.execution_mode, ExecutionMode::Agent);
        let history = service.list_run_history(definition.skill_id).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].executed_by, "agent-coordinator");
        assert!(history[0].summary.contains(&definition.name));
    }

    #[test]
    fn snapshot_round_trip_moves_runs_and_definitions() {
        let service = SkillService::new();
        let draft = service.create_draft(make_request("MA20")).unwrap();
        let definition = service.publish_draft(draft.draft_id).unwrap();
        let context = SkillRunContext {
            execution_mode: ExecutionMode::Agent,
            executed_by: "snapshot-test".into(),
        };
        service
            .run_definition_with_context(definition.skill_id, json!({ "symbol": "NVDA" }), context)
            .unwrap();

        let snapshot = service.export_snapshot().unwrap();
        let clone = SkillService::new();
        clone.import_snapshot(snapshot).unwrap();
        assert_eq!(
            clone.list_definitions(&definition.user_id).unwrap().len(),
            1
        );
        assert_eq!(
            clone.list_run_history(definition.skill_id).unwrap().len(),
            1
        );
    }
}
