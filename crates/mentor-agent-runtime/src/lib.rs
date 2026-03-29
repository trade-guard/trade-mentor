use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use mentor_coach::{BehaviorEvent, CoachEngine, CurrentActionEvaluationRequest};
use mentor_core::{InstrumentType, MentorError, MentorResult, PositionSide, UserId, utc_now};
use mentor_inbox::{InboxService, InboxSnapshot};
use mentor_market::QuoteCacheService;
use mentor_memory::MemoryService;
use mentor_skill::{
    CreateSkillDraftRequest, ExecutionMode, SkillDefinition, SkillRunContext, SkillService,
};
use mentor_trade::{CommitHoldingDraftRequest, CreateHoldingDraftRequest, TradeService};
use mentor_watch::{
    CreateAlertRule, CreateWatchTarget, TriggerCondition, WatchIntent, WatchService,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    DirectTools,
    PlanThenAct,
    React,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRole {
    MainCoach,
    WatchScout,
    SkillPlanner,
    RiskOfficer,
    ExecutionClerk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentIntent {
    RecordBuy,
    CreateWatchMa20,
    CreatePlaybook,
    ScanPlaybook,
    EvaluateAction,
    DailyBrief,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Planned,
    Completed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMessage {
    pub message_id: Uuid,
    pub author: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStep {
    pub step_id: Uuid,
    pub role: AgentRole,
    pub title: String,
    pub detail: String,
    pub status: StepStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSession {
    pub session_id: Uuid,
    pub user_id: UserId,
    pub mode: AgentMode,
    pub latest_intent: AgentIntent,
    pub messages: Vec<AgentMessage>,
    pub last_steps: Vec<AgentStep>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRequest {
    pub user_id: UserId,
    pub session_id: Option<Uuid>,
    pub message: String,
    pub mode: Option<AgentMode>,
    pub context: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentExecutionResult {
    pub session: AgentSession,
    pub intent: AgentIntent,
    pub reply: String,
    pub touched_modules: Vec<String>,
    pub inbox: Option<InboxSnapshot>,
    pub payload: Value,
}

#[derive(Debug, Default)]
struct SessionRepository {
    sessions_by_user: HashMap<String, HashMap<Uuid, AgentSession>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRuntimeRepositorySnapshot {
    pub sessions: Vec<AgentSession>,
}

#[derive(Debug, Clone)]
pub struct AgentRuntimeService {
    repo: Arc<RwLock<SessionRepository>>,
    coach: Arc<CoachEngine>,
    watch: Arc<WatchService>,
    skill: Arc<SkillService>,
    market: Arc<QuoteCacheService>,
    memory: Arc<MemoryService>,
    trade: Arc<TradeService>,
    inbox: Arc<InboxService>,
}

impl AgentRuntimeService {
    pub fn new(
        coach: Arc<CoachEngine>,
        watch: Arc<WatchService>,
        skill: Arc<SkillService>,
        market: Arc<QuoteCacheService>,
        memory: Arc<MemoryService>,
        trade: Arc<TradeService>,
        inbox: Arc<InboxService>,
    ) -> Self {
        Self {
            repo: Arc::new(RwLock::new(SessionRepository::default())),
            coach,
            watch,
            skill,
            market,
            memory,
            trade,
            inbox,
        }
    }

    pub fn start_session(
        &self,
        user_id: UserId,
        mode: Option<AgentMode>,
    ) -> MentorResult<AgentSession> {
        let session = AgentSession {
            session_id: Uuid::new_v4(),
            user_id: user_id.clone(),
            mode: mode.unwrap_or(AgentMode::PlanThenAct),
            latest_intent: AgentIntent::Unknown,
            messages: Vec::new(),
            last_steps: Vec::new(),
            created_at: utc_now(),
            updated_at: utc_now(),
        };
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("agent session repository lock poisoned".into()))?;
        repo.sessions_by_user
            .entry(user_id.0)
            .or_default()
            .insert(session.session_id, session.clone());
        Ok(session)
    }

    pub fn export_snapshot(&self) -> MentorResult<AgentRuntimeRepositorySnapshot> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("agent session repository lock poisoned".into()))?;
        let sessions = repo
            .sessions_by_user
            .values()
            .flat_map(|bucket| bucket.values().cloned())
            .collect();
        Ok(AgentRuntimeRepositorySnapshot { sessions })
    }

    pub fn import_snapshot(&self, snapshot: AgentRuntimeRepositorySnapshot) -> MentorResult<()> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("agent session repository lock poisoned".into()))?;
        let mut sessions_by_user: HashMap<String, HashMap<Uuid, AgentSession>> = HashMap::new();
        for session in snapshot.sessions {
            sessions_by_user
                .entry(session.user_id.0.clone())
                .or_default()
                .insert(session.session_id, session);
        }
        repo.sessions_by_user = sessions_by_user;
        Ok(())
    }

    pub fn get_session(&self, user_id: &UserId, session_id: Uuid) -> MentorResult<AgentSession> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("agent session repository lock poisoned".into()))?;
        repo.sessions_by_user
            .get(&user_id.0)
            .and_then(|bucket| bucket.get(&session_id))
            .cloned()
            .ok_or_else(|| MentorError::NotFound(format!("agent session {session_id}")))
    }

    pub fn handle_user_message(&self, request: AgentRequest) -> MentorResult<AgentExecutionResult> {
        let intent = classify_intent(&request.message);
        let session_id = request.session_id.unwrap_or_else(|| Uuid::new_v4());
        let mut session = self
            .get_session(&request.user_id, session_id)
            .unwrap_or(AgentSession {
                session_id,
                user_id: request.user_id.clone(),
                mode: request.mode.unwrap_or(AgentMode::PlanThenAct),
                latest_intent: AgentIntent::Unknown,
                messages: Vec::new(),
                last_steps: Vec::new(),
                created_at: utc_now(),
                updated_at: utc_now(),
            });

        session.messages.push(AgentMessage {
            message_id: Uuid::new_v4(),
            author: "user".into(),
            content: request.message.clone(),
            created_at: utc_now(),
        });
        session.latest_intent = intent;

        let result = match intent {
            AgentIntent::RecordBuy => {
                self.execute_record_buy(&session, &request.message, request.context)
            }
            AgentIntent::CreateWatchMa20 => {
                self.execute_watch_ma20(&session, &request.message, request.context)
            }
            AgentIntent::CreatePlaybook => {
                self.execute_create_playbook(&session, &request.message, request.context)
            }
            AgentIntent::ScanPlaybook => self.execute_scan_playbook(&session, request.context),
            AgentIntent::EvaluateAction => {
                self.execute_evaluate_action(&session, &request.message, request.context)
            }
            AgentIntent::DailyBrief => self.execute_daily_brief(&session),
            AgentIntent::Unknown => Ok(ExecutionDraft {
                reply: "我理解到的是泛化问题，当前更适合走观察/剧本/评估这几类明确路径。".into(),
                touched_modules: vec!["agent_runtime".into()],
                inbox: None,
                payload: json!({"hint": "try record-buy / watch / playbook / evaluate"}),
                steps: vec![AgentStep {
                    step_id: Uuid::new_v4(),
                    role: AgentRole::MainCoach,
                    title: "Clarify intent".into(),
                    detail: "message could not be mapped to a concrete workflow".into(),
                    status: StepStatus::Skipped,
                }],
            }),
        }?;

        session.last_steps = result.steps.clone();
        session.messages.push(AgentMessage {
            message_id: Uuid::new_v4(),
            author: "assistant".into(),
            content: result.reply.clone(),
            created_at: utc_now(),
        });
        session.updated_at = utc_now();
        self.upsert_session(session.clone())?;

        Ok(AgentExecutionResult {
            session,
            intent,
            reply: result.reply,
            touched_modules: result.touched_modules,
            inbox: result.inbox,
            payload: result.payload,
        })
    }

    fn upsert_session(&self, session: AgentSession) -> MentorResult<()> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("agent session repository lock poisoned".into()))?;
        repo.sessions_by_user
            .entry(session.user_id.0.clone())
            .or_default()
            .insert(session.session_id, session);
        Ok(())
    }

    fn execute_record_buy(
        &self,
        session: &AgentSession,
        message: &str,
        context: Option<Value>,
    ) -> MentorResult<ExecutionDraft> {
        let symbol = extract_symbol(message, context.as_ref())
            .ok_or_else(|| MentorError::InvalidInput("symbol is required for record buy".into()))?;
        let quantity = extract_decimal(context.as_ref(), "quantity");
        let entry_price = extract_decimal(context.as_ref(), "entry_price");
        let stop_loss = extract_decimal(context.as_ref(), "stop_loss");
        let take_profit = extract_decimal(context.as_ref(), "take_profit");
        let setup_tag = context
            .as_ref()
            .and_then(|value| value.get("setup_tag"))
            .and_then(Value::as_str)
            .map(str::to_owned);

        let draft = self.trade.create_holding_draft(CreateHoldingDraftRequest {
            user_id: session.user_id.clone(),
            symbol: symbol.clone(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            quantity,
            entry_price,
            stop_loss,
            take_profit,
            account_label: None,
            setup_tag,
        })?;
        let _ = self.coach.ingest_event(
            session.user_id.clone(),
            BehaviorEvent::HoldingDraftCreated {
                draft: draft.clone(),
            },
        );

        let mut steps = vec![completed_step(
            AgentRole::ExecutionClerk,
            "Create holding draft",
            format!("saved {symbol} as holding draft"),
        )];
        let mut payload = json!({ "holding_draft": draft });
        let mut reply = format!("已把 {symbol} 先记成持仓草稿。");

        if let (Some(quantity), Some(entry_price)) = (quantity, entry_price) {
            let lot = self.trade.commit_holding_draft(
                draft.draft_id,
                CommitHoldingDraftRequest {
                    quantity,
                    entry_price,
                    stop_loss,
                    take_profit,
                    account_label: None,
                },
            )?;
            self.market
                .subscribe_symbol(lot.user_id.clone(), lot.symbol.clone());
            let _ = self.coach.ingest_event(
                session.user_id.clone(),
                BehaviorEvent::HoldingCommitted { lot: lot.clone() },
            );
            steps.push(completed_step(
                AgentRole::ExecutionClerk,
                "Commit holding",
                format!("committed {symbol} into active holding"),
            ));
            payload = json!({ "holding": lot });
            reply = format!("已把 {symbol} 记录成正式持仓，并纳入后续教练跟踪。");
        }

        Ok(ExecutionDraft {
            reply,
            touched_modules: vec!["trade".into(), "coach".into(), "market".into()],
            inbox: None,
            payload,
            steps,
        })
    }

    fn execute_watch_ma20(
        &self,
        session: &AgentSession,
        message: &str,
        context: Option<Value>,
    ) -> MentorResult<ExecutionDraft> {
        let symbol = extract_symbol(message, context.as_ref())
            .ok_or_else(|| MentorError::InvalidInput("symbol is required for watch flow".into()))?;
        let thesis = context
            .as_ref()
            .and_then(|value| value.get("thesis"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| message.to_owned());
        let require_confirmation = context
            .as_ref()
            .and_then(|value| value.get("require_confirmation"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let cooldown = context
            .as_ref()
            .and_then(|value| value.get("notify_cooldown_minutes"))
            .and_then(Value::as_u64)
            .unwrap_or(60) as u32;

        let target = self.watch.create_watch_target(CreateWatchTarget {
            user_id: session.user_id.clone(),
            symbol: symbol.clone(),
            instrument_type: InstrumentType::Stock,
            note: None,
            intent: WatchIntent {
                thesis,
                setup_tag: Some("MA20_PULLBACK".into()),
                trigger_hint: Some("ma20".into()),
            },
        })?;
        self.market
            .subscribe_symbol(target.user_id.clone(), target.symbol.clone());
        let alert = self.watch.add_alert_rule(
            &target.user_id,
            target.watch_id,
            CreateAlertRule {
                condition: TriggerCondition::PriceTouchesMa20,
                notify_cooldown_minutes: cooldown,
                require_confirmation,
            },
        )?;
        let _ = self.coach.ingest_event(
            session.user_id.clone(),
            BehaviorEvent::WatchTargetChanged {
                symbol: target.symbol.clone(),
                change: mentor_coach::WatchTargetChange::Added,
                intent: Some(target.intent.clone()),
            },
        );

        Ok(ExecutionDraft {
            reply: format!("已为 {symbol} 建立 MA20 观察和提醒。"),
            touched_modules: vec!["watch".into(), "market".into(), "coach".into()],
            inbox: None,
            payload: json!({ "watch_target": target, "alert_rule": alert }),
            steps: vec![
                completed_step(
                    AgentRole::WatchScout,
                    "Create watch target",
                    format!("watch {symbol} for MA20 pullback"),
                ),
                completed_step(
                    AgentRole::WatchScout,
                    "Add alert rule",
                    "attach MA20 trigger policy",
                ),
            ],
        })
    }

    fn execute_create_playbook(
        &self,
        session: &AgentSession,
        message: &str,
        context: Option<Value>,
    ) -> MentorResult<ExecutionDraft> {
        let name = context
            .as_ref()
            .and_then(|value| value.get("name"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| infer_playbook_name(message));
        let draft = self.skill.create_draft(CreateSkillDraftRequest {
            user_id: session.user_id.clone(),
            name,
            prompt: message.to_owned(),
            workflow_steps: vec![
                "load universe".into(),
                "scan indicators".into(),
                "rank by coach fit".into(),
            ],
            allowed_tools: None,
            output_schema: None,
            risk_policy: None,
            eval_cases: None,
            workflow_strategy: None,
            default_execution_mode: Some(ExecutionMode::Agent),
        })?;
        let definition = self.skill.publish_draft(draft.draft_id)?;
        let _ = self.coach.ingest_event(
            session.user_id.clone(),
            BehaviorEvent::SkillPublished {
                skill_id: definition.skill_id,
                name: definition.name.clone(),
                setup_tag: definition
                    .compiled_spec
                    .as_ref()
                    .map(|spec| spec.trigger_summary.clone()),
                trigger_summary: definition
                    .compiled_spec
                    .as_ref()
                    .map(|spec| spec.trigger_summary.clone())
                    .unwrap_or_else(|| "custom prompt trigger".into()),
            },
        );

        Ok(ExecutionDraft {
            reply: format!("已发布交易剧本：{}。", definition.name),
            touched_modules: vec!["skill".into(), "coach".into()],
            inbox: None,
            payload: json!({ "skill_definition": definition }),
            steps: vec![
                completed_step(
                    AgentRole::SkillPlanner,
                    "Create draft",
                    "compile prompt into draft",
                ),
                completed_step(
                    AgentRole::SkillPlanner,
                    "Publish playbook",
                    "activate compiled skill",
                ),
            ],
        })
    }

    fn execute_scan_playbook(
        &self,
        session: &AgentSession,
        context: Option<Value>,
    ) -> MentorResult<ExecutionDraft> {
        let skill_definition =
            resolve_skill_definition(&self.skill, &session.user_id, context.as_ref())?;
        let symbols = resolve_scan_symbols(
            &self.watch,
            &self.market,
            &session.user_id,
            &skill_definition,
        )?;
        let matches = build_scan_matches(
            &self.market,
            &self.coach,
            &self.skill,
            &skill_definition,
            &session.user_id,
            &symbols,
        );
        let inbox = self
            .inbox
            .build_scan_snapshot(&session.user_id, &skill_definition, &matches);

        Ok(ExecutionDraft {
            reply: if matches.is_empty() {
                "当前没有符合该交易剧本的标的。".into()
            } else {
                format!("已扫描出 {} 个候选标的。", matches.len())
            },
            touched_modules: vec![
                "skill".into(),
                "market".into(),
                "watch".into(),
                "inbox".into(),
            ],
            inbox: Some(inbox),
            payload: json!({ "skill_definition": skill_definition, "matches": matches }),
            steps: vec![
                completed_step(
                    AgentRole::SkillPlanner,
                    "Resolve playbook",
                    "load latest published skill definition",
                ),
                completed_step(
                    AgentRole::SkillPlanner,
                    "Scan universe",
                    format!("scan {} symbols", symbols.len()),
                ),
            ],
        })
    }

    fn execute_evaluate_action(
        &self,
        session: &AgentSession,
        message: &str,
        context: Option<Value>,
    ) -> MentorResult<ExecutionDraft> {
        let symbol = extract_symbol(message, context.as_ref())
            .ok_or_else(|| MentorError::InvalidInput("symbol is required for evaluation".into()))?;
        let request = CurrentActionEvaluationRequest {
            user_id: session.user_id.clone(),
            symbol: symbol.clone(),
            intended_side: if message.contains("做空") || message.to_lowercase().contains("short")
            {
                PositionSide::Short
            } else {
                PositionSide::Long
            },
            requested_action: message.to_owned(),
            entry_price: extract_decimal(context.as_ref(), "entry_price"),
            stop_loss: extract_decimal(context.as_ref(), "stop_loss"),
            take_profit: extract_decimal(context.as_ref(), "take_profit"),
            setup_tag: context
                .as_ref()
                .and_then(|value| value.get("setup_tag"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            notes: Some(message.to_owned()),
            trade_context: self
                .trade
                .get_symbol_context(&session.user_id, &symbol)
                .ok(),
            override_count: context
                .as_ref()
                .and_then(|value| value.get("override_count"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
        };
        let evaluation = self.coach.evaluate_current_action(&request)?;
        let inbox = self.inbox.build_action_snapshot(&evaluation);
        let reply = if let Some(intervention) = &evaluation.intervention {
            intervention.message.clone()
        } else {
            "当前动作没有命中高风险模式，可以继续观察或按计划执行。".into()
        };

        Ok(ExecutionDraft {
            reply,
            touched_modules: vec!["coach".into(), "inbox".into()],
            inbox: Some(inbox),
            payload: json!({ "evaluation": evaluation }),
            steps: vec![completed_step(
                AgentRole::RiskOfficer,
                "Evaluate action",
                "compare against profile, similarity and counterfactuals",
            )],
        })
    }

    fn execute_daily_brief(&self, session: &AgentSession) -> MentorResult<ExecutionDraft> {
        let watch_targets = self.watch.list_watch_targets(&session.user_id)?;
        let skills = self.skill.list_definitions(&session.user_id)?;
        let profile = self.coach.get_discipline_profile(&session.user_id).ok();
        let memory_summary = self.memory.create_context_summary(
            &session.user_id,
            vec![
                format!("watch_targets={}", watch_targets.len()),
                format!("skills={}", skills.len()),
                format!("has_profile={}", profile.is_some()),
            ],
        )?;
        let inbox = self.inbox.build_daily_brief(
            &session.user_id,
            profile.as_ref(),
            &watch_targets,
            &skills,
        );

        Ok(ExecutionDraft {
            reply: "已整理今天该看什么。".into(),
            touched_modules: vec![
                "watch".into(),
                "skill".into(),
                "coach".into(),
                "memory".into(),
                "inbox".into(),
            ],
            inbox: Some(inbox),
            payload: json!({ "context_summary": memory_summary }),
            steps: vec![completed_step(
                AgentRole::MainCoach,
                "Build daily brief",
                "aggregate watchlist, playbooks and coach focus",
            )],
        })
    }
}

#[derive(Debug, Clone)]
struct ExecutionDraft {
    reply: String,
    touched_modules: Vec<String>,
    inbox: Option<InboxSnapshot>,
    payload: Value,
    steps: Vec<AgentStep>,
}

fn completed_step(
    role: AgentRole,
    title: impl Into<String>,
    detail: impl Into<String>,
) -> AgentStep {
    AgentStep {
        step_id: Uuid::new_v4(),
        role,
        title: title.into(),
        detail: detail.into(),
        status: StepStatus::Completed,
    }
}

fn classify_intent(message: &str) -> AgentIntent {
    let normalized = message.to_lowercase();
    if (normalized.contains("买了") || normalized.contains("建仓") || normalized.contains("record"))
        && (normalized.contains("记录") || normalized.contains("记") || normalized.contains("下来"))
    {
        return AgentIntent::RecordBuy;
    }
    if (normalized.contains("新建") || normalized.contains("创建"))
        && (normalized.contains("剧本") || normalized.contains("playbook"))
    {
        return AgentIntent::CreatePlaybook;
    }
    if normalized.contains("ma20") && normalized.contains("提醒") {
        return AgentIntent::CreateWatchMa20;
    }
    if normalized.contains("扫描")
        && (normalized.contains("剧本") || normalized.contains("票") || normalized.contains("标的"))
    {
        return AgentIntent::ScanPlaybook;
    }
    if normalized.contains("值不值得")
        || normalized.contains("不设止损")
        || normalized.contains("追这个")
        || normalized.contains("该不该")
    {
        return AgentIntent::EvaluateAction;
    }
    if normalized.contains("今天")
        && (normalized.contains("看什么")
            || normalized.contains("brief")
            || normalized.contains("该看"))
    {
        return AgentIntent::DailyBrief;
    }
    AgentIntent::Unknown
}

fn extract_symbol(message: &str, context: Option<&Value>) -> Option<String> {
    if let Some(symbol) = context
        .and_then(|value| value.get("symbol"))
        .and_then(Value::as_str)
    {
        return Some(symbol.trim().to_uppercase());
    }

    message
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .find(|token| {
            token
                .chars()
                .any(|character| character.is_ascii_alphabetic())
                && token.len() <= 10
                && !matches!(
                    token.to_lowercase().as_str(),
                    "ma20" | "macd" | "playbook" | "rsi" | "trade"
                )
        })
        .map(|token| token.to_uppercase())
}

fn extract_decimal(context: Option<&Value>, key: &str) -> Option<Decimal> {
    let raw = context?.get(key)?;
    match raw {
        Value::String(value) => Decimal::from_str(value).ok(),
        Value::Number(value) => Decimal::from_str(&value.to_string()).ok(),
        _ => None,
    }
}

fn infer_playbook_name(message: &str) -> String {
    if message.to_lowercase().contains("macd") {
        "MACD Playbook".into()
    } else if message.to_lowercase().contains("ma20") {
        "MA20 Playbook".into()
    } else {
        "Custom Playbook".into()
    }
}

fn resolve_skill_definition(
    skill_service: &SkillService,
    user_id: &UserId,
    context: Option<&Value>,
) -> MentorResult<SkillDefinition> {
    if let Some(skill_id) = context
        .and_then(|value| value.get("skill_id"))
        .and_then(Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
    {
        return skill_service.get_definition(skill_id);
    }

    skill_service
        .list_definitions(user_id)?
        .into_iter()
        .next()
        .ok_or_else(|| MentorError::NotFound(format!("no skill definitions for {}", user_id.0)))
}

fn resolve_scan_symbols(
    watch: &WatchService,
    market: &QuoteCacheService,
    user_id: &UserId,
    definition: &SkillDefinition,
) -> MentorResult<Vec<String>> {
    let spec = definition
        .compiled_spec
        .as_ref()
        .ok_or_else(|| MentorError::InvalidInput("compiled skill spec is missing".into()))?;

    let symbols = match spec.scan_universe {
        mentor_skill::ScanUniverse::WatchlistOnly => watch
            .list_watch_targets(user_id)?
            .into_iter()
            .map(|item| item.symbol)
            .collect::<Vec<_>>(),
        mentor_skill::ScanUniverse::ThemePool => market.subscriptions_for_user(user_id),
        mentor_skill::ScanUniverse::FullMarket => market
            .list_quotes()
            .into_iter()
            .map(|quote| quote.symbol)
            .collect::<Vec<_>>(),
    };
    Ok(symbols)
}

fn build_scan_matches(
    market: &QuoteCacheService,
    coach: &CoachEngine,
    skill_service: &SkillService,
    definition: &SkillDefinition,
    user_id: &UserId,
    symbols: &[String],
) -> Vec<mentor_inbox::SkillScanMatch> {
    let Some(spec) = definition.compiled_spec.as_ref() else {
        return Vec::new();
    };
    let profile = coach.get_discipline_profile(user_id).ok();

    let mut matches = symbols
        .iter()
        .filter_map(|symbol| {
            let skill_run = skill_service
                .run_definition_with_context(
                    definition.skill_id,
                    json!({ "symbol": symbol }),
                    SkillRunContext {
                        execution_mode: ExecutionMode::Agent,
                        executed_by: "agent-runtime".into(),
                    },
                )
                .ok();
            let quote = market.get_quote(symbol);
            let mut matched_indicators = Vec::new();
            for indicator in &spec.required_indicators {
                let indicator_value =
                    market.latest_indicator_for(symbol, *indicator, spec.timeframe.as_deref());
                let signal =
                    market.latest_signal_for(symbol, *indicator, spec.timeframe.as_deref());
                if indicator_value.is_none() && signal.is_none() {
                    return None;
                }
                matched_indicators.push(indicator_name(*indicator).to_owned());
            }

            let mut reasons = vec![spec.trigger_summary.clone()];
            if let Some(skill_run) = &skill_run {
                reasons.push(skill_run.trigger_hint.clone());
            }
            if let Some(quote) = &quote {
                reasons.push(format!("latest price {}", quote.price));
            }

            let coach_fit_score = profile
                .as_ref()
                .map(|profile| {
                    let text = format!("{} {}", definition.name, definition.prompt).to_lowercase();
                    let setup_bonus = profile
                        .preferred_setups
                        .iter()
                        .any(|setup| text.contains(&setup.setup_tag.to_lowercase()));
                    if setup_bonus { 0.82 } else { 0.63 }
                })
                .unwrap_or(0.55);

            Some(mentor_inbox::SkillScanMatch {
                symbol: symbol.clone(),
                summary: reasons.join("；"),
                matched_indicators,
                coach_fit_score,
                reasons,
            })
        })
        .collect::<Vec<_>>();

    matches.sort_by(|left, right| {
        right
            .coach_fit_score
            .total_cmp(&left.coach_fit_score)
            .then_with(|| left.symbol.cmp(&right.symbol))
    });
    matches
}

fn indicator_name(kind: mentor_market::IndicatorKind) -> &'static str {
    match kind {
        mentor_market::IndicatorKind::Ma20 => "MA20",
        mentor_market::IndicatorKind::Macd => "MACD",
        mentor_market::IndicatorKind::Rsi => "RSI",
        mentor_market::IndicatorKind::VolumeSpike => "VOLUME_SPIKE",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentor_market::{IndicatorKind, IndicatorValue, QuoteSnapshot};

    fn runtime() -> AgentRuntimeService {
        AgentRuntimeService::new(
            Arc::new(CoachEngine::default()),
            Arc::new(WatchService::default()),
            Arc::new(SkillService::new()),
            Arc::new(QuoteCacheService::default()),
            Arc::new(MemoryService::new()),
            Arc::new(TradeService::default()),
            Arc::new(InboxService::new()),
        )
    }

    #[test]
    fn classifies_main_user_intents() {
        assert_eq!(
            classify_intent("我买了 NVDA 记录下来"),
            AgentIntent::RecordBuy
        );
        assert_eq!(
            classify_intent("NVDA 到 MA20 提醒我"),
            AgentIntent::CreateWatchMa20
        );
        assert_eq!(
            classify_intent("扫描一下符合我这个剧本的票"),
            AgentIntent::ScanPlaybook
        );
    }

    #[test]
    fn runtime_records_buy_with_structured_context() {
        let runtime = runtime();
        let result = runtime
            .handle_user_message(AgentRequest {
                user_id: UserId("u1".into()),
                session_id: None,
                message: "我买了 NVDA 记录下来".into(),
                mode: None,
                context: Some(json!({
                    "symbol": "NVDA",
                    "quantity": "10",
                    "entry_price": "600",
                    "stop_loss": "580",
                    "take_profit": "630"
                })),
            })
            .unwrap();

        assert_eq!(result.intent, AgentIntent::RecordBuy);
        assert!(result.payload.get("holding").is_some());
    }

    #[test]
    fn runtime_creates_watch_flow() {
        let runtime = runtime();
        let result = runtime
            .handle_user_message(AgentRequest {
                user_id: UserId("u2".into()),
                session_id: None,
                message: "NVDA 到 MA20 提醒我".into(),
                mode: None,
                context: None,
            })
            .unwrap();

        assert_eq!(result.intent, AgentIntent::CreateWatchMa20);
        assert!(result.payload.get("watch_target").is_some());
    }

    #[test]
    fn runtime_scans_latest_playbook() {
        let runtime = runtime();
        let playbook = runtime
            .handle_user_message(AgentRequest {
                user_id: UserId("u3".into()),
                session_id: None,
                message: "新建一个交易剧本：MA20 提醒我".into(),
                mode: None,
                context: Some(json!({"name": "MA20 Playbook"})),
            })
            .unwrap();
        assert_eq!(playbook.intent, AgentIntent::CreatePlaybook);

        runtime
            .watch
            .create_watch_target(CreateWatchTarget {
                user_id: UserId("u3".into()),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                note: None,
                intent: WatchIntent {
                    thesis: "wait".into(),
                    setup_tag: Some("MA20_PULLBACK".into()),
                    trigger_hint: Some("ma20".into()),
                },
            })
            .unwrap();
        runtime.market.upsert_quote(QuoteSnapshot {
            symbol: "NVDA".into(),
            instrument_type: InstrumentType::Stock,
            price: Decimal::from_str("1000").unwrap(),
            quote_time: utc_now(),
            source: "test".into(),
            stale: false,
            fallback_used: false,
        });
        runtime.market.store_indicator(IndicatorValue {
            symbol: "NVDA".into(),
            timeframe: "1d".into(),
            indicator: IndicatorKind::Ma20,
            value: Decimal::ONE,
            as_of: utc_now(),
        });

        let result = runtime
            .handle_user_message(AgentRequest {
                user_id: UserId("u3".into()),
                session_id: None,
                message: "扫描一下符合我这个剧本的票".into(),
                mode: None,
                context: None,
            })
            .unwrap();
        assert_eq!(result.intent, AgentIntent::ScanPlaybook);
        assert!(result.inbox.is_some());
    }

    #[test]
    fn runtime_evaluate_action_uses_trade_context() {
        let runtime = runtime();
        runtime
            .trade
            .create_plan(mentor_trade::CreateTradePlanRequest {
                user_id: UserId("u3b".into()),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                planned_entry_price: Decimal::from_str("620").unwrap(),
                planned_stop_loss: Some(Decimal::from_str("600").unwrap()),
                planned_take_profit: Some(Decimal::from_str("660").unwrap()),
                setup_tag: Some("BREAKOUT".into()),
            })
            .unwrap();
        runtime
            .trade
            .record_plan_deviation(mentor_trade::RecordPlanDeviationRequest {
                user_id: UserId("u3b".into()),
                symbol: "NVDA".into(),
                setup_tag: Some("BREAKOUT".into()),
                kind: mentor_trade::PlanDeviationKind::OverrideRisk,
                expected: "respect stop".into(),
                actual: "override 1".into(),
                severity: 30,
            })
            .unwrap();
        runtime
            .trade
            .record_plan_deviation(mentor_trade::RecordPlanDeviationRequest {
                user_id: UserId("u3b".into()),
                symbol: "NVDA".into(),
                setup_tag: Some("BREAKOUT".into()),
                kind: mentor_trade::PlanDeviationKind::OverrideRisk,
                expected: "respect stop".into(),
                actual: "override 2".into(),
                severity: 35,
            })
            .unwrap();

        let result = runtime
            .handle_user_message(AgentRequest {
                user_id: UserId("u3b".into()),
                session_id: None,
                message: "我准备追 NVDA，不设止损，这个值不值得".into(),
                mode: None,
                context: Some(json!({
                    "symbol": "NVDA",
                    "entry_price": "620",
                    "take_profit": "660",
                    "setup_tag": "BREAKOUT"
                })),
            })
            .unwrap();

        let reasons = result.payload["evaluation"]["intervention"]["challenge_reasons"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        assert!(reasons.contains(&"consecutive_risk_overrides"));
        assert!(!reasons.contains(&"missing_stop_loss"));
    }

    #[test]
    fn snapshot_round_trip_preserves_sessions() {
        let runtime_service = runtime();
        let user_id = UserId("snapshot-user".into());
        let session = runtime_service
            .start_session(user_id.clone(), Some(AgentMode::React))
            .unwrap();
        runtime_service
            .handle_user_message(AgentRequest {
                user_id: user_id.clone(),
                session_id: Some(session.session_id),
                message: "我买了 NVDA 记录下来".into(),
                mode: None,
                context: None,
            })
            .unwrap();

        let snapshot = runtime_service.export_snapshot().unwrap();

        let clone = runtime();
        clone.import_snapshot(snapshot).unwrap();
        let restored = clone
            .get_session(&user_id, session.session_id)
            .expect("session should exist");
        assert_eq!(restored.user_id, user_id);
        assert!(restored.latest_intent == AgentIntent::RecordBuy);
        assert!(restored.messages.len() >= 2);
    }
}
