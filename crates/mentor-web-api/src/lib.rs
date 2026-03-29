use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use futures_util::TryStreamExt;
use mentor_agent_runtime::{
    AgentMode, AgentRequest, AgentRuntimeRepositorySnapshot, AgentRuntimeService,
};
use mentor_coach::{
    BehaviorEvent, CoachEngine, CoachSnapshot, CoachingInterventionStatus,
    CurrentActionEvaluationRequest, WatchTargetChange,
};
use mentor_core::{InstrumentType, PositionSide, UserId};
use mentor_inbox::{InboxService, SkillScanMatch};
use mentor_market::{
    DerivedSignal, IndicatorKind, IndicatorValue, MarketStateSnapshot, QuoteCacheService,
    QuoteSnapshot,
};
use mentor_memory::{GhostMemory, MemoryService, MemorySnapshot};
use mentor_skill::{
    CreateSkillDraftRequest, ExecutionMode, ScanUniverse, SkillDefinition, SkillRepositorySnapshot,
    SkillService, UpdateSkillDraftRequest,
};
use mentor_trade::{
    CommitHoldingDraftRequest, CreateHoldingDraftRequest, CreateTradePlanRequest,
    RecordPlanDeviationRequest, RecordShadowOutcomeRequest, TradePlanStatus, TradeService,
    TradeSnapshot, UpdateTradePlanRequest,
};
use mentor_watch::{
    CreateAlertRule, CreateWatchTarget, MarketTriggerContext, TriggerCondition,
    TriggerEvaluationInput, UpdateWatchTarget, WatchIntent, WatchReviewState, WatchService,
    WatchSnapshot, WatchTarget,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower_http::cors::CorsLayer;
use tracing::info;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    agent_runtime: Arc<AgentRuntimeService>,
    coach: Arc<CoachEngine>,
    watch: Arc<WatchService>,
    skill: Arc<SkillService>,
    market: Arc<QuoteCacheService>,
    memory: Arc<MemoryService>,
    trade: Arc<TradeService>,
    inbox: Arc<InboxService>,
    langgraph_base_url: String,
    langgraph_http: reqwest::Client,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceStateSnapshot {
    pub market: MarketStateSnapshot,
    pub watch: WatchSnapshot,
    pub trade: TradeSnapshot,
    pub coach: CoachSnapshot,
    pub memory: MemorySnapshot,
    pub skill: SkillRepositorySnapshot,
    pub agent_runtime: AgentRuntimeRepositorySnapshot,
}

pub fn build_app(
    agent_runtime: Arc<AgentRuntimeService>,
    coach: Arc<CoachEngine>,
    watch: Arc<WatchService>,
    skill: Arc<SkillService>,
    market: Arc<QuoteCacheService>,
    memory: Arc<MemoryService>,
    trade: Arc<TradeService>,
    inbox: Arc<InboxService>,
) -> Router {
    let state = AppState {
        agent_runtime,
        coach,
        watch,
        skill,
        market,
        memory,
        trade,
        inbox,
        langgraph_base_url: default_langgraph_base_url(),
        langgraph_http: reqwest::Client::new(),
    };

    Router::new()
        .route("/", get(handle_playground))
        .route("/playground", get(handle_playground))
        .route("/health", get(handle_health))
        .route("/api/langgraph/health", get(handle_langgraph_health))
        .route("/api/langgraph/invoke", post(handle_langgraph_invoke))
        .route("/api/langgraph/stream", post(handle_langgraph_stream))
        .route("/api/agent/sessions", post(handle_create_agent_session))
        .route(
            "/api/agent/sessions/{user_id}/{session_id}",
            get(handle_get_agent_session),
        )
        .route("/api/agent/messages", post(handle_agent_message))
        .route(
            "/api/state/snapshot",
            get(handle_export_state_snapshot).post(handle_import_state_snapshot),
        )
        .route("/api/coach/events", post(handle_ingest_event))
        .route("/api/coach/profile/{user_id}", get(handle_profile))
        .route("/api/coach/history/{user_id}", get(handle_history))
        .route("/api/coach/similarity", post(handle_similarity))
        .route("/api/coach/evaluate", post(handle_evaluate))
        .route(
            "/api/coach/interventions/build",
            post(handle_build_intervention),
        )
        .route(
            "/api/coach/interventions/{user_id}/{intervention_id}/status",
            post(handle_update_intervention_status),
        )
        .route("/api/watch/targets", post(handle_create_watch_target))
        .route(
            "/api/watch/targets/{user_id}",
            get(handle_list_watch_targets),
        )
        .route("/api/watch/overview/{user_id}", get(handle_watch_overview))
        .route(
            "/api/watch/targets/{user_id}/{watch_id}",
            get(handle_get_watch_target)
                .put(handle_update_watch_target)
                .delete(handle_delete_watch_target),
        )
        .route(
            "/api/watch/targets/{user_id}/{watch_id}/alerts",
            post(handle_add_alert_rule),
        )
        .route(
            "/api/watch/targets/{user_id}/{watch_id}/alerts/{alert_id}",
            delete(handle_remove_alert_rule),
        )
        .route(
            "/api/watch/triggers/evaluate",
            post(handle_evaluate_triggers),
        )
        .route(
            "/api/watch/triggers/auto-evaluate",
            post(handle_auto_evaluate_triggers),
        )
        .route(
            "/api/market/quotes",
            get(handle_list_quotes).post(handle_upsert_quote),
        )
        .route("/api/market/quotes/{symbol}", get(handle_get_quote))
        .route("/api/market/indicators", post(handle_store_indicator))
        .route("/api/market/signals", post(handle_store_signal))
        .route(
            "/api/market/subscriptions",
            post(handle_subscribe_market_symbol),
        )
        .route(
            "/api/market/subscriptions/{user_id}",
            get(handle_get_market_subscription),
        )
        .route(
            "/api/market/subscriptions/{user_id}/{symbol}",
            delete(handle_unsubscribe_market_symbol),
        )
        .route("/api/memory/ghosts", post(handle_record_ghost_memory))
        .route(
            "/api/memory/ghosts/{user_id}",
            get(handle_list_ghost_memories),
        )
        .route(
            "/api/memory/ghosts/{user_id}/{symbol}",
            get(handle_list_symbol_ghost_memories),
        )
        .route("/api/memory/dna/{user_id}", get(handle_get_user_dna))
        .route(
            "/api/memory/context/{user_id}",
            get(handle_get_memory_context).post(handle_generate_memory_context),
        )
        .route("/api/trade/plans", post(handle_create_trade_plan))
        .route(
            "/api/trade/users/{user_id}/plans",
            get(handle_list_trade_plans),
        )
        .route(
            "/api/trade/context/{user_id}/{symbol}",
            get(handle_get_trade_context),
        )
        .route("/api/trade/plans/{plan_id}", put(handle_update_trade_plan))
        .route(
            "/api/trade/plans/{plan_id}/cancel",
            post(handle_cancel_trade_plan),
        )
        .route(
            "/api/trade/holdings/drafts",
            post(handle_create_holding_draft),
        )
        .route(
            "/api/trade/holdings/drafts/{draft_id}/commit",
            post(handle_commit_holding_draft),
        )
        .route(
            "/api/trade/holdings/{user_id}",
            get(handle_list_holding_lots),
        )
        .route("/api/trade/deviations", post(handle_record_plan_deviation))
        .route(
            "/api/trade/deviations/{user_id}",
            get(handle_list_plan_deviations),
        )
        .route(
            "/api/trade/shadow-outcomes",
            post(handle_record_shadow_outcome),
        )
        .route(
            "/api/trade/shadow-outcomes/{user_id}",
            get(handle_list_shadow_outcomes),
        )
        .route("/api/skills/drafts", post(handle_create_skill_draft))
        .route(
            "/api/skills/drafts/{draft_id}",
            put(handle_update_skill_draft),
        )
        .route(
            "/api/skills/drafts/{draft_id}/publish",
            post(handle_publish_skill_draft),
        )
        .route("/api/skills/{user_id}", get(handle_list_skill_definitions))
        .route(
            "/api/skills/definitions/{skill_id}",
            get(handle_get_skill_definition),
        )
        .route(
            "/api/skills/{skill_id}/history",
            get(handle_skill_run_history),
        )
        .route(
            "/api/skills/{skill_id}/run",
            post(handle_run_skill_definition),
        )
        .route(
            "/api/skills/{skill_id}/evaluate",
            post(handle_evaluate_skill_definition),
        )
        .route(
            "/api/skills/{skill_id}/scan",
            post(handle_scan_skill_definition),
        )
        .route("/api/inbox/brief/{user_id}", get(handle_inbox_brief))
        .route("/api/flows/record-buy", post(handle_flow_record_buy))
        .route("/api/flows/watch/ma20", post(handle_flow_watch_ma20))
        .route("/api/flows/playbooks", post(handle_flow_create_playbook))
        .with_state(state)
        .layer(CorsLayer::permissive())
}

const PLAYGROUND_HTML: &str = include_str!("playground.html");

fn default_langgraph_base_url() -> String {
    std::env::var("MENTOR_LANGGRAPH_BASE_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8090".to_owned())
        .trim_end_matches('/')
        .to_owned()
}

fn default_langgraph_context() -> Value {
    json!({})
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LangGraphInvokeRequest {
    user_id: String,
    message: String,
    mode: Option<String>,
    session_id: Option<String>,
    #[serde(default = "default_langgraph_context")]
    context: Value,
}

async fn relay_upstream_json(response: reqwest::Response) -> axum::response::Response {
    let status =
        StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);

    match response.text().await {
        Ok(body) => (
            status,
            [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
            body,
        )
            .into_response(),
        Err(error) => json_error(
            StatusCode::BAD_GATEWAY,
            format!("failed to read upstream response: {error}"),
        ),
    }
}

async fn handle_playground() -> Html<&'static str> {
    Html(PLAYGROUND_HTML)
}

async fn handle_health() -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "service": "trade-mentor"
    }))
}

async fn handle_langgraph_health(State(state): State<AppState>) -> axum::response::Response {
    match state
        .langgraph_http
        .get(format!("{}/health", state.langgraph_base_url))
        .send()
        .await
    {
        Ok(response) => relay_upstream_json(response).await,
        Err(error) => json_error(
            StatusCode::BAD_GATEWAY,
            format!("langgraph health request failed: {error}"),
        ),
    }
}

async fn handle_langgraph_invoke(
    State(state): State<AppState>,
    Json(request): Json<LangGraphInvokeRequest>,
) -> axum::response::Response {
    match state
        .langgraph_http
        .post(format!("{}/invoke", state.langgraph_base_url))
        .json(&request)
        .send()
        .await
    {
        Ok(response) => relay_upstream_json(response).await,
        Err(error) => json_error(
            StatusCode::BAD_GATEWAY,
            format!("langgraph invoke request failed: {error}"),
        ),
    }
}

async fn handle_langgraph_stream(
    State(state): State<AppState>,
    Json(request): Json<LangGraphInvokeRequest>,
) -> axum::response::Response {
    match state
        .langgraph_http
        .post(format!("{}/stream", state.langgraph_base_url))
        .json(&request)
        .send()
        .await
    {
        Ok(response) => relay_upstream_stream(response).await,
        Err(error) => json_error(
            StatusCode::BAD_GATEWAY,
            format!("langgraph stream request failed: {error}"),
        ),
    }
}

async fn relay_upstream_stream(response: reqwest::Response) -> axum::response::Response {
    let status =
        StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);

    if !status.is_success() {
        return relay_upstream_json(response).await;
    }

    let stream = response.bytes_stream().map_err(std::io::Error::other);

    (
        status,
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::CONNECTION, "keep-alive"),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

#[derive(Deserialize)]
struct CreateAgentSessionRequest {
    user_id: UserId,
    mode: Option<AgentMode>,
}

async fn handle_create_agent_session(
    State(state): State<AppState>,
    Json(request): Json<CreateAgentSessionRequest>,
) -> axum::response::Response {
    match state
        .agent_runtime
        .start_session(request.user_id, request.mode)
    {
        Ok(session) => Json(json!({ "session": session })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_get_agent_session(
    State(state): State<AppState>,
    Path((user_id, session_id)): Path<(String, String)>,
) -> axum::response::Response {
    let session_id = match Uuid::parse_str(&session_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state
        .agent_runtime
        .get_session(&UserId(user_id), session_id)
    {
        Ok(session) => Json(json!({ "session": session })).into_response(),
        Err(error) => json_error(StatusCode::NOT_FOUND, error.to_string()),
    }
}

async fn handle_agent_message(
    State(state): State<AppState>,
    Json(request): Json<AgentRequest>,
) -> axum::response::Response {
    match state.agent_runtime.handle_user_message(request) {
        Ok(result) => Json(json!({ "result": result })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_export_state_snapshot(State(state): State<AppState>) -> axum::response::Response {
    let watch = match state.watch.export_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let trade = match state.trade.export_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let coach = match state.coach.take_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let memory = match state.memory.export_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let skill = match state.skill.export_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let agent_runtime = match state.agent_runtime.export_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    Json(json!({
        "snapshot": WorkspaceStateSnapshot {
            market: state.market.export_snapshot(),
            watch,
            trade,
            coach,
            memory,
            skill,
            agent_runtime,
        }
    }))
    .into_response()
}

async fn handle_import_state_snapshot(
    State(state): State<AppState>,
    Json(snapshot): Json<WorkspaceStateSnapshot>,
) -> axum::response::Response {
    state.market.import_snapshot(snapshot.market);
    if let Err(error) = state.watch.import_snapshot(snapshot.watch) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string());
    }
    if let Err(error) = state.trade.import_snapshot(snapshot.trade) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string());
    }
    if let Err(error) = state.coach.restore_snapshot(snapshot.coach) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string());
    }
    if let Err(error) = state.memory.restore_snapshot(snapshot.memory) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string());
    }
    if let Err(error) = state.skill.import_snapshot(snapshot.skill) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string());
    }
    if let Err(error) = state.agent_runtime.import_snapshot(snapshot.agent_runtime) {
        return json_error(StatusCode::BAD_REQUEST, error.to_string());
    }

    Json(json!({ "restored": true })).into_response()
}

#[derive(Deserialize)]
struct IngestEventRequest {
    user_id: String,
    event: BehaviorEvent,
}

async fn handle_ingest_event(
    State(state): State<AppState>,
    Json(request): Json<IngestEventRequest>,
) -> axum::response::Response {
    info!("ingesting event for user={}", request.user_id);
    match state
        .coach
        .ingest_event(UserId(request.user_id), request.event)
    {
        Ok(profile) => Json(json!({ "profile": profile })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_profile(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.coach.get_discipline_profile(&UserId(user_id)) {
        Ok(profile) => Json(json!({ "profile": profile })).into_response(),
        Err(error) => json_error(StatusCode::NOT_FOUND, error.to_string()),
    }
}

async fn handle_history(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.coach.get_history(&UserId(user_id)) {
        Ok(history) => Json(json!({ "history": history })).into_response(),
        Err(error) => json_error(StatusCode::NOT_FOUND, error.to_string()),
    }
}

async fn handle_similarity(
    State(state): State<AppState>,
    Json(request): Json<CurrentActionEvaluationRequest>,
) -> axum::response::Response {
    let request = hydrate_trade_evaluation_request(&state, request);
    match state.coach.find_similarity_cases(&request) {
        Ok(cases) => Json(json!({ "cases": cases })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_evaluate(
    State(state): State<AppState>,
    Json(request): Json<CurrentActionEvaluationRequest>,
) -> axum::response::Response {
    let request = hydrate_trade_evaluation_request(&state, request);
    match state.coach.evaluate_current_action(&request) {
        Ok(result) => {
            let inbox = state.inbox.build_action_snapshot(&result);
            Json(json!({ "evaluation": result, "inbox": inbox })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_build_intervention(
    State(state): State<AppState>,
    Json(request): Json<CurrentActionEvaluationRequest>,
) -> axum::response::Response {
    let request = hydrate_trade_evaluation_request(&state, request);
    match state.coach.build_coaching_intervention(&request) {
        Ok(intervention) => Json(json!({ "intervention": intervention })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

#[derive(Deserialize)]
struct UpdateInterventionStatusRequest {
    status: CoachingInterventionStatus,
}

async fn handle_update_intervention_status(
    State(state): State<AppState>,
    Path((user_id, intervention_id)): Path<(String, String)>,
    Json(request): Json<UpdateInterventionStatusRequest>,
) -> axum::response::Response {
    let intervention_id = match Uuid::parse_str(&intervention_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state
        .coach
        .update_intervention_status(&UserId(user_id), intervention_id, request.status)
    {
        Ok(intervention) => Json(json!({ "intervention": intervention })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_create_watch_target(
    State(state): State<AppState>,
    Json(request): Json<CreateWatchTarget>,
) -> axum::response::Response {
    match state.watch.create_watch_target(request.clone()) {
        Ok(target) => {
            state
                .market
                .subscribe_symbol(target.user_id.clone(), target.symbol.clone());
            let _ = state.coach.ingest_event(
                target.user_id.clone(),
                BehaviorEvent::WatchTargetChanged {
                    symbol: target.symbol.clone(),
                    change: WatchTargetChange::Added,
                    intent: Some(target.intent.clone()),
                },
            );
            Json(json!({ "watch_target": target })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

#[derive(Debug, Deserialize, Default)]
struct WatchTargetsQuery {
    include_market: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WatchTargetOverview {
    watch_id: Uuid,
    symbol: String,
    review_state: WatchReviewState,
    setup_tag: Option<String>,
    subscription_active: bool,
    quote: Option<QuoteSnapshot>,
    latest_indicators: Vec<IndicatorValue>,
    latest_signals: Vec<DerivedSignal>,
}

async fn handle_list_watch_targets(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Query(query): Query<WatchTargetsQuery>,
) -> axum::response::Response {
    let user_id = UserId(user_id);
    match state.watch.list_watch_targets(&user_id) {
        Ok(targets) => {
            if query.include_market.unwrap_or(false) {
                let overview = build_watch_overview(&state, &user_id, &targets);
                Json(json!({ "watch_targets": targets, "overview": overview })).into_response()
            } else {
                Json(json!({ "watch_targets": targets })).into_response()
            }
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_watch_overview(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    let user_id = UserId(user_id);
    match state.watch.list_watch_targets(&user_id) {
        Ok(targets) => {
            let overview = build_watch_overview(&state, &user_id, &targets);
            Json(json!({ "watch_targets": targets, "overview": overview })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_get_watch_target(
    State(state): State<AppState>,
    Path((user_id, watch_id)): Path<(String, String)>,
) -> axum::response::Response {
    let watch_id = match Uuid::parse_str(&watch_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.watch.get_watch_target(&UserId(user_id), watch_id) {
        Ok(target) => Json(json!({ "watch_target": target })).into_response(),
        Err(error) => json_error(StatusCode::NOT_FOUND, error.to_string()),
    }
}

async fn handle_update_watch_target(
    State(state): State<AppState>,
    Path((user_id, watch_id)): Path<(String, String)>,
    Json(request): Json<UpdateWatchTarget>,
) -> axum::response::Response {
    let watch_id = match Uuid::parse_str(&watch_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let user = UserId(user_id);

    match state.watch.update_watch_target(&user, watch_id, request) {
        Ok(target) => {
            let _ = state.coach.ingest_event(
                user,
                BehaviorEvent::WatchTargetChanged {
                    symbol: target.symbol.clone(),
                    change: WatchTargetChange::Updated,
                    intent: Some(target.intent.clone()),
                },
            );
            Json(json!({ "watch_target": target })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_delete_watch_target(
    State(state): State<AppState>,
    Path((user_id, watch_id)): Path<(String, String)>,
) -> axum::response::Response {
    let watch_id = match Uuid::parse_str(&watch_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let user = UserId(user_id);
    let existing = state.watch.get_watch_target(&user, watch_id).ok();

    match state.watch.delete_watch_target(&user, watch_id) {
        Ok(true) => {
            if let Some(target) = existing {
                state.market.unsubscribe_symbol(&user, &target.symbol);
                let _ = state.coach.ingest_event(
                    user,
                    BehaviorEvent::WatchTargetChanged {
                        symbol: target.symbol,
                        change: WatchTargetChange::Removed,
                        intent: Some(target.intent),
                    },
                );
            }
            Json(json!({ "deleted": true })).into_response()
        }
        Ok(false) => json_error(StatusCode::NOT_FOUND, "watch target not found".to_owned()),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_add_alert_rule(
    State(state): State<AppState>,
    Path((user_id, watch_id)): Path<(String, String)>,
    Json(request): Json<CreateAlertRule>,
) -> axum::response::Response {
    let watch_id = match Uuid::parse_str(&watch_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state
        .watch
        .add_alert_rule(&UserId(user_id), watch_id, request)
    {
        Ok(alert) => Json(json!({ "alert_rule": alert })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_remove_alert_rule(
    State(state): State<AppState>,
    Path((user_id, watch_id, alert_id)): Path<(String, String, String)>,
) -> axum::response::Response {
    let watch_id = match Uuid::parse_str(&watch_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let alert_id = match Uuid::parse_str(&alert_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state
        .watch
        .remove_alert_rule(&UserId(user_id), watch_id, alert_id)
    {
        Ok(removed) => Json(json!({ "removed": removed })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_evaluate_triggers(
    State(state): State<AppState>,
    Json(request): Json<TriggerEvaluationInput>,
) -> axum::response::Response {
    match state.watch.evaluate_triggers(request.clone()) {
        Ok(hits) => {
            for hit in &hits {
                let _ = state.coach.ingest_event(
                    request.user_id.clone(),
                    BehaviorEvent::AlertTriggered {
                        symbol: hit.symbol.clone(),
                        trigger_summary: hit.reason.clone(),
                    },
                );
            }
            let inbox = state.inbox.build_watch_snapshot(&request.user_id, &hits);
            Json(json!({ "hits": hits, "inbox": inbox })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

#[derive(Debug, Clone, Deserialize)]
struct AutoTriggerEvaluationRequest {
    user_id: UserId,
    symbol: String,
    occurred_at: Option<chrono::DateTime<chrono::Utc>>,
    thesis_invalidated: Option<bool>,
    custom_rule_matches: Option<Vec<String>>,
    ma_touch_tolerance_bps: Option<u32>,
}

async fn handle_auto_evaluate_triggers(
    State(state): State<AppState>,
    Json(request): Json<AutoTriggerEvaluationRequest>,
) -> axum::response::Response {
    let market_context = build_market_trigger_context(&state, &request.symbol, &request);
    let occurred_at = request.occurred_at.unwrap_or_else(chrono::Utc::now);
    let derived_input = match TriggerEvaluationInput::from_market_context(
        request.user_id.clone(),
        request.symbol.clone(),
        occurred_at,
        market_context.clone(),
    ) {
        Ok(input) => input,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.watch.evaluate_triggers(derived_input.clone()) {
        Ok(hits) => {
            for hit in &hits {
                let _ = state.coach.ingest_event(
                    request.user_id.clone(),
                    BehaviorEvent::AlertTriggered {
                        symbol: hit.symbol.clone(),
                        trigger_summary: hit.reason.clone(),
                    },
                );
            }
            let inbox = state.inbox.build_watch_snapshot(&request.user_id, &hits);
            Json(json!({
                "hits": hits,
                "inbox": inbox,
                "derived_input": derived_input,
                "market_context": market_context
            }))
            .into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_upsert_quote(
    State(state): State<AppState>,
    Json(request): Json<QuoteSnapshot>,
) -> axum::response::Response {
    state.market.upsert_quote(request.clone());
    Json(json!({ "quote": state.market.get_quote(&request.symbol) })).into_response()
}

async fn handle_list_quotes(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({ "quotes": state.market.list_quotes() }))
}

async fn handle_get_quote(
    State(state): State<AppState>,
    Path(symbol): Path<String>,
) -> axum::response::Response {
    match state.market.get_quote(&symbol) {
        Some(quote) => Json(json!({ "quote": quote })).into_response(),
        None => json_error(
            StatusCode::NOT_FOUND,
            format!("quote not found for {symbol}"),
        ),
    }
}

async fn handle_store_indicator(
    State(state): State<AppState>,
    Json(request): Json<IndicatorValue>,
) -> impl IntoResponse {
    state.market.store_indicator(request.clone());
    Json(json!({ "indicator": request }))
}

async fn handle_store_signal(
    State(state): State<AppState>,
    Json(request): Json<DerivedSignal>,
) -> impl IntoResponse {
    state.market.store_signal(request.clone());
    Json(json!({ "signal": request }))
}

#[derive(Deserialize)]
struct MarketSubscriptionRequest {
    user_id: UserId,
    symbol: String,
}

async fn handle_subscribe_market_symbol(
    State(state): State<AppState>,
    Json(request): Json<MarketSubscriptionRequest>,
) -> impl IntoResponse {
    let subscribed = state
        .market
        .subscribe_symbol(request.user_id.clone(), request.symbol.clone());
    Json(json!({
        "subscribed": subscribed,
        "symbols": state.market.subscriptions_for_user(&request.user_id),
    }))
}

async fn handle_get_market_subscription(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> impl IntoResponse {
    let user_id = UserId(user_id);
    Json(json!({
        "symbols": state.market.subscriptions_for_user(&user_id),
        "quotes": state.market.list_subscribed_quotes(&user_id),
    }))
}

async fn handle_unsubscribe_market_symbol(
    State(state): State<AppState>,
    Path((user_id, symbol)): Path<(String, String)>,
) -> impl IntoResponse {
    let user_id = UserId(user_id);
    let removed = state.market.unsubscribe_symbol(&user_id, &symbol);
    Json(json!({
        "removed": removed,
        "symbols": state.market.subscriptions_for_user(&user_id),
    }))
}

#[derive(Deserialize)]
struct RecordGhostMemoryRequest {
    user_id: UserId,
    symbol: String,
    summary: String,
    pain_score: rust_decimal::Decimal,
}

#[derive(Deserialize)]
struct GenerateContextSummaryRequest {
    evidence: Vec<String>,
}

async fn handle_record_ghost_memory(
    State(state): State<AppState>,
    Json(request): Json<RecordGhostMemoryRequest>,
) -> axum::response::Response {
    let ghost = GhostMemory {
        memory_id: Uuid::new_v4().to_string(),
        user_id: request.user_id,
        symbol: request.symbol.trim().to_uppercase(),
        summary: request.summary,
        pain_score: request.pain_score,
        created_at: chrono::Utc::now(),
    };

    match state.memory.record_ghost(ghost.clone()) {
        Ok(()) => Json(json!({ "ghost_memory": ghost })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_list_ghost_memories(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.memory.list_ghosts(&UserId(user_id)) {
        Ok(ghosts) => Json(json!({ "ghost_memories": ghosts })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_list_symbol_ghost_memories(
    State(state): State<AppState>,
    Path((user_id, symbol)): Path<(String, String)>,
) -> axum::response::Response {
    match state
        .memory
        .list_ghosts_by_symbol(&UserId(user_id), &symbol)
    {
        Ok(ghosts) => Json(json!({ "ghost_memories": ghosts })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_get_user_dna(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.memory.synthesize_user_dna(&UserId(user_id)) {
        Ok(dna) => Json(json!({ "user_dna": dna })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_generate_memory_context(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Json(request): Json<GenerateContextSummaryRequest>,
) -> axum::response::Response {
    match state
        .memory
        .create_context_summary(&UserId(user_id), request.evidence)
    {
        Ok(summary) => Json(json!({ "context_summary": summary })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_get_memory_context(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.memory.latest_summary(&UserId(user_id)) {
        Ok(summary) => Json(json!({ "context_summary": summary })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_create_trade_plan(
    State(state): State<AppState>,
    Json(request): Json<CreateTradePlanRequest>,
) -> axum::response::Response {
    match state.trade.create_plan(request.clone()) {
        Ok(plan) => {
            state
                .market
                .subscribe_symbol(plan.user_id.clone(), plan.symbol.clone());
            let _ = state.coach.ingest_event(
                plan.user_id.clone(),
                BehaviorEvent::TradePlanCreated { plan: plan.clone() },
            );
            Json(json!({ "plan": plan })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

#[derive(Deserialize)]
struct TradePlanListQuery {
    status: Option<TradePlanStatus>,
}

async fn handle_list_trade_plans(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Query(query): Query<TradePlanListQuery>,
) -> axum::response::Response {
    match state.trade.list_plans(&UserId(user_id), query.status) {
        Ok(plans) => Json(json!({ "plans": plans })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_get_trade_context(
    State(state): State<AppState>,
    Path((user_id, symbol)): Path<(String, String)>,
) -> axum::response::Response {
    match state.trade.get_symbol_context(&UserId(user_id), &symbol) {
        Ok(trade_context) => Json(json!({ "trade_context": trade_context })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_update_trade_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
    Json(request): Json<UpdateTradePlanRequest>,
) -> axum::response::Response {
    let plan_id = match Uuid::parse_str(&plan_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.trade.update_plan(plan_id, request) {
        Ok(plan) => {
            let _ = state.coach.ingest_event(
                plan.user_id.clone(),
                BehaviorEvent::TradePlanUpdated { plan: plan.clone() },
            );
            Json(json!({ "plan": plan })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_cancel_trade_plan(
    State(state): State<AppState>,
    Path(plan_id): Path<String>,
) -> axum::response::Response {
    let plan_id = match Uuid::parse_str(&plan_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.trade.cancel_plan(plan_id) {
        Ok(plan) => {
            let _ = state.coach.ingest_event(
                plan.user_id.clone(),
                BehaviorEvent::TradePlanCancelled {
                    plan_id: plan.plan_id,
                    symbol: plan.symbol.clone(),
                },
            );
            Json(json!({ "plan": plan })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_create_holding_draft(
    State(state): State<AppState>,
    Json(request): Json<CreateHoldingDraftRequest>,
) -> axum::response::Response {
    match state.trade.create_holding_draft(request) {
        Ok(draft) => {
            let _ = state.coach.ingest_event(
                draft.user_id.clone(),
                BehaviorEvent::HoldingDraftCreated {
                    draft: draft.clone(),
                },
            );
            Json(json!({ "holding_draft": draft })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_commit_holding_draft(
    State(state): State<AppState>,
    Path(draft_id): Path<String>,
    Json(request): Json<CommitHoldingDraftRequest>,
) -> axum::response::Response {
    let draft_id = match Uuid::parse_str(&draft_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.trade.commit_holding_draft(draft_id, request) {
        Ok(lot) => {
            state
                .market
                .subscribe_symbol(lot.user_id.clone(), lot.symbol.clone());
            let _ = state.coach.ingest_event(
                lot.user_id.clone(),
                BehaviorEvent::HoldingCommitted { lot: lot.clone() },
            );
            Json(json!({ "holding": lot })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_list_holding_lots(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.trade.list_holding_lots(&UserId(user_id)) {
        Ok(holdings) => Json(json!({ "holdings": holdings })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_record_plan_deviation(
    State(state): State<AppState>,
    Json(request): Json<RecordPlanDeviationRequest>,
) -> axum::response::Response {
    match state.trade.record_plan_deviation(request) {
        Ok(deviation) => {
            let _ = state.coach.ingest_event(
                deviation.user_id.clone(),
                BehaviorEvent::PlanDeviationDetected {
                    deviation: deviation.clone(),
                },
            );
            Json(json!({ "deviation": deviation })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_list_plan_deviations(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.trade.list_plan_deviations(&UserId(user_id)) {
        Ok(deviations) => Json(json!({ "deviations": deviations })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_record_shadow_outcome(
    State(state): State<AppState>,
    Json(request): Json<RecordShadowOutcomeRequest>,
) -> axum::response::Response {
    match state.trade.record_shadow_outcome(request) {
        Ok(outcome) => {
            let _ = state.coach.ingest_event(
                outcome.user_id.clone(),
                BehaviorEvent::ShadowOrderClosed {
                    outcome: outcome.clone(),
                },
            );
            Json(json!({ "shadow_outcome": outcome })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_list_shadow_outcomes(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.trade.list_shadow_outcomes(&UserId(user_id)) {
        Ok(outcomes) => Json(json!({ "shadow_outcomes": outcomes })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_create_skill_draft(
    State(state): State<AppState>,
    Json(request): Json<CreateSkillDraftRequest>,
) -> axum::response::Response {
    match state.skill.create_draft(request) {
        Ok(draft) => Json(json!({ "skill_draft": draft })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_update_skill_draft(
    State(state): State<AppState>,
    Path(draft_id): Path<String>,
    Json(request): Json<UpdateSkillDraftRequest>,
) -> axum::response::Response {
    let draft_id = match Uuid::parse_str(&draft_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.skill.update_draft(draft_id, request) {
        Ok(draft) => Json(json!({ "skill_draft": draft })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_publish_skill_draft(
    State(state): State<AppState>,
    Path(draft_id): Path<String>,
) -> axum::response::Response {
    let draft_id = match Uuid::parse_str(&draft_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.skill.publish_draft(draft_id) {
        Ok(definition) => {
            ingest_skill_published(&state, &definition);
            Json(json!({ "skill_definition": definition })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_list_skill_definitions(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    match state.skill.list_definitions(&UserId(user_id)) {
        Ok(definitions) => Json(json!({ "skills": definitions })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_get_skill_definition(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> axum::response::Response {
    let skill_id = match Uuid::parse_str(&skill_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.skill.get_definition(skill_id) {
        Ok(definition) => Json(json!({ "skill_definition": definition })).into_response(),
        Err(error) => json_error(StatusCode::NOT_FOUND, error.to_string()),
    }
}

async fn handle_skill_run_history(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> axum::response::Response {
    let skill_id = match Uuid::parse_str(&skill_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.skill.list_run_history(skill_id) {
        Ok(history) => Json(json!({ "history": history })).into_response(),
        Err(error) => json_error(StatusCode::NOT_FOUND, error.to_string()),
    }
}

async fn handle_run_skill_definition(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Json(input): Json<Value>,
) -> axum::response::Response {
    let skill_id = match Uuid::parse_str(&skill_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.skill.run_definition(skill_id, input) {
        Ok(run) => Json(json!({ "run": run })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn handle_evaluate_skill_definition(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
) -> axum::response::Response {
    let skill_id = match Uuid::parse_str(&skill_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.skill.evaluate_definition(skill_id) {
        Ok(report) => Json(json!({ "evaluation": report })).into_response(),
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

#[derive(Deserialize)]
struct SkillScanRequest {
    user_id: UserId,
    symbols: Option<Vec<String>>,
}

async fn handle_scan_skill_definition(
    State(state): State<AppState>,
    Path(skill_id): Path<String>,
    Json(request): Json<SkillScanRequest>,
) -> axum::response::Response {
    let skill_id = match Uuid::parse_str(&skill_id) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    let definition = match state.skill.get_definition(skill_id) {
        Ok(definition) => definition,
        Err(error) => return json_error(StatusCode::NOT_FOUND, error.to_string()),
    };

    match build_scan_matches(&state, &definition, &request.user_id, request.symbols) {
        Ok(matches) => {
            let inbox = state
                .inbox
                .build_scan_snapshot(&request.user_id, &definition, &matches);
            Json(json!({
                "skill_definition": definition,
                "matches": matches,
                "inbox": inbox
            }))
            .into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error),
    }
}

async fn handle_inbox_brief(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
) -> axum::response::Response {
    let user_id = UserId(user_id);
    let watch_targets = match state.watch.list_watch_targets(&user_id) {
        Ok(items) => items,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let skills = match state.skill.list_definitions(&user_id) {
        Ok(items) => items,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let profile = state.coach.get_discipline_profile(&user_id).ok();
    let inbox = state
        .inbox
        .build_daily_brief(&user_id, profile.as_ref(), &watch_targets, &skills);
    Json(json!({ "inbox": inbox })).into_response()
}

#[derive(Deserialize)]
struct FlowRecordBuyRequest {
    user_id: UserId,
    symbol: String,
    instrument_type: InstrumentType,
    quantity: Value,
    entry_price: Value,
    stop_loss: Option<Value>,
    take_profit: Option<Value>,
    account_label: Option<String>,
    setup_tag: Option<String>,
    side: Option<PositionSide>,
}

async fn handle_flow_record_buy(
    State(state): State<AppState>,
    Json(request): Json<FlowRecordBuyRequest>,
) -> axum::response::Response {
    let draft_request = CreateHoldingDraftRequest {
        user_id: request.user_id.clone(),
        symbol: request.symbol.clone(),
        instrument_type: request.instrument_type,
        side: request.side.unwrap_or(PositionSide::Long),
        quantity: serde_json::from_value(request.quantity.clone()).ok(),
        entry_price: serde_json::from_value(request.entry_price.clone()).ok(),
        stop_loss: request
            .stop_loss
            .clone()
            .and_then(|value| serde_json::from_value(value).ok()),
        take_profit: request
            .take_profit
            .clone()
            .and_then(|value| serde_json::from_value(value).ok()),
        account_label: request.account_label.clone(),
        setup_tag: request.setup_tag.clone(),
    };

    let draft = match state.trade.create_holding_draft(draft_request) {
        Ok(draft) => draft,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let _ = state.coach.ingest_event(
        draft.user_id.clone(),
        BehaviorEvent::HoldingDraftCreated {
            draft: draft.clone(),
        },
    );

    let quantity = match serde_json::from_value(request.quantity) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let entry_price = match serde_json::from_value(request.entry_price) {
        Ok(value) => value,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    let commit_request = CommitHoldingDraftRequest {
        quantity,
        entry_price,
        stop_loss: request
            .stop_loss
            .and_then(|value| serde_json::from_value(value).ok()),
        take_profit: request
            .take_profit
            .and_then(|value| serde_json::from_value(value).ok()),
        account_label: request.account_label,
    };

    match state
        .trade
        .commit_holding_draft(draft.draft_id, commit_request)
    {
        Ok(lot) => {
            state
                .market
                .subscribe_symbol(lot.user_id.clone(), lot.symbol.clone());
            let _ = state.coach.ingest_event(
                lot.user_id.clone(),
                BehaviorEvent::HoldingCommitted { lot: lot.clone() },
            );
            Json(json!({ "holding": lot })).into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

#[derive(Deserialize)]
struct FlowWatchMa20Request {
    user_id: UserId,
    symbol: String,
    instrument_type: InstrumentType,
    thesis: String,
    note: Option<String>,
    notify_cooldown_minutes: Option<u32>,
    require_confirmation: Option<bool>,
}

async fn handle_flow_watch_ma20(
    State(state): State<AppState>,
    Json(request): Json<FlowWatchMa20Request>,
) -> axum::response::Response {
    let target = match state.watch.create_watch_target(CreateWatchTarget {
        user_id: request.user_id.clone(),
        symbol: request.symbol.clone(),
        instrument_type: request.instrument_type,
        note: request.note.clone(),
        intent: WatchIntent {
            thesis: request.thesis,
            setup_tag: Some("MA20_PULLBACK".into()),
            trigger_hint: Some("ma20".into()),
        },
    }) {
        Ok(target) => target,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    state
        .market
        .subscribe_symbol(target.user_id.clone(), target.symbol.clone());
    let alert = match state.watch.add_alert_rule(
        &target.user_id,
        target.watch_id,
        CreateAlertRule {
            condition: TriggerCondition::PriceTouchesMa20,
            notify_cooldown_minutes: request.notify_cooldown_minutes.unwrap_or(60),
            require_confirmation: request.require_confirmation.unwrap_or(true),
        },
    ) {
        Ok(alert) => alert,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    let _ = state.coach.ingest_event(
        target.user_id.clone(),
        BehaviorEvent::WatchTargetChanged {
            symbol: target.symbol.clone(),
            change: WatchTargetChange::Added,
            intent: Some(target.intent.clone()),
        },
    );

    Json(json!({
        "watch_target": target,
        "alert_rule": alert,
        "subscriptions": state.market.subscriptions_for_user(&request.user_id),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct FlowCreatePlaybookRequest {
    user_id: UserId,
    name: String,
    prompt: String,
    workflow_steps: Option<Vec<String>>,
}

async fn handle_flow_create_playbook(
    State(state): State<AppState>,
    Json(request): Json<FlowCreatePlaybookRequest>,
) -> axum::response::Response {
    let draft = match state.skill.create_draft(CreateSkillDraftRequest {
        user_id: request.user_id,
        name: request.name,
        prompt: request.prompt,
        workflow_steps: request.workflow_steps.unwrap_or_else(|| {
            vec![
                "load watchlist".into(),
                "scan indicators".into(),
                "rank by coach fit".into(),
            ]
        }),
        allowed_tools: None,
        output_schema: None,
        risk_policy: None,
        eval_cases: None,
        workflow_strategy: None,
        default_execution_mode: Some(ExecutionMode::Agent),
    }) {
        Ok(draft) => draft,
        Err(error) => return json_error(StatusCode::BAD_REQUEST, error.to_string()),
    };

    match state.skill.publish_draft(draft.draft_id) {
        Ok(definition) => {
            ingest_skill_published(&state, &definition);
            Json(json!({
                "skill_draft": draft,
                "skill_definition": definition
            }))
            .into_response()
        }
        Err(error) => json_error(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

fn ingest_skill_published(state: &AppState, definition: &SkillDefinition) {
    let _ = state.coach.ingest_event(
        definition.user_id.clone(),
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
                .unwrap_or_else(|| "custom prompt trigger".to_owned()),
        },
    );
}

fn hydrate_trade_evaluation_request(
    state: &AppState,
    mut request: CurrentActionEvaluationRequest,
) -> CurrentActionEvaluationRequest {
    if request.trade_context.is_none() {
        request.trade_context = state
            .trade
            .get_symbol_context(&request.user_id, &request.symbol)
            .ok();
    }
    request
}

fn build_watch_overview(
    state: &AppState,
    user_id: &UserId,
    targets: &[WatchTarget],
) -> Vec<WatchTargetOverview> {
    let subscribed_symbols = state
        .market
        .subscriptions_for_user(user_id)
        .into_iter()
        .collect::<BTreeSet<_>>();

    let mut overview = targets
        .iter()
        .map(|target| {
            let mut latest_indicators = [
                IndicatorKind::Ma20,
                IndicatorKind::Macd,
                IndicatorKind::Rsi,
                IndicatorKind::VolumeSpike,
            ]
            .into_iter()
            .filter_map(|indicator| {
                state
                    .market
                    .latest_indicator_for(&target.symbol, indicator, None)
            })
            .collect::<Vec<_>>();
            latest_indicators.sort_by(|left, right| right.as_of.cmp(&left.as_of));

            let mut latest_signals = state.market.signals_for(&target.symbol);
            latest_signals.sort_by(|left, right| right.detected_at.cmp(&left.detected_at));
            latest_signals.truncate(3);

            WatchTargetOverview {
                watch_id: target.watch_id,
                symbol: target.symbol.clone(),
                review_state: target.review_state.clone(),
                setup_tag: target.intent.setup_tag.clone(),
                subscription_active: subscribed_symbols.contains(&target.symbol),
                quote: state.market.get_quote(&target.symbol),
                latest_indicators,
                latest_signals,
            }
        })
        .collect::<Vec<_>>();

    overview.sort_by(|left, right| left.symbol.cmp(&right.symbol));
    overview
}

fn build_market_trigger_context(
    state: &AppState,
    symbol: &str,
    request: &AutoTriggerEvaluationRequest,
) -> MarketTriggerContext {
    let quote = state.market.get_quote(symbol);
    let ma20 = state
        .market
        .latest_indicator_for(symbol, IndicatorKind::Ma20, None);
    let latest_signal_summaries = state
        .market
        .signals_for(symbol)
        .into_iter()
        .map(|signal| signal.summary)
        .collect::<Vec<_>>();

    MarketTriggerContext {
        current_price: quote.as_ref().map(|item| item.price),
        ma20_price: ma20.as_ref().map(|item| item.value),
        quote_stale: quote.as_ref().map(|item| item.stale).unwrap_or(true),
        latest_signal_summaries,
        thesis_invalidated: request.thesis_invalidated.unwrap_or(false),
        custom_rule_matches: request.custom_rule_matches.clone().unwrap_or_default(),
        ma_touch_tolerance_bps: request.ma_touch_tolerance_bps,
    }
}

fn build_scan_matches(
    state: &AppState,
    definition: &SkillDefinition,
    user_id: &UserId,
    requested_symbols: Option<Vec<String>>,
) -> Result<Vec<SkillScanMatch>, String> {
    let spec = definition
        .compiled_spec
        .as_ref()
        .ok_or_else(|| "skill definition is missing compiled spec".to_owned())?;

    let symbols = resolve_scan_symbols(state, definition, user_id, requested_symbols)?;
    let profile = state.coach.get_discipline_profile(user_id).ok();
    let mut matches = symbols
        .iter()
        .filter_map(|symbol| scan_symbol(state, definition, &profile, symbol))
        .collect::<Vec<_>>();

    matches.sort_by(|left, right| {
        right
            .coach_fit_score
            .total_cmp(&left.coach_fit_score)
            .then_with(|| left.symbol.cmp(&right.symbol))
    });

    if matches.is_empty() && matches!(spec.scan_universe, ScanUniverse::WatchlistOnly) {
        return Ok(Vec::new());
    }

    Ok(matches)
}

fn resolve_scan_symbols(
    state: &AppState,
    definition: &SkillDefinition,
    user_id: &UserId,
    requested_symbols: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    let normalized_requested = normalize_symbols(requested_symbols.unwrap_or_default());
    if !normalized_requested.is_empty() {
        return Ok(normalized_requested);
    }

    let spec = definition
        .compiled_spec
        .as_ref()
        .ok_or_else(|| "skill definition is missing compiled spec".to_owned())?;

    let symbols = match spec.scan_universe {
        ScanUniverse::WatchlistOnly => state
            .watch
            .list_watch_targets(user_id)
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|item| item.symbol)
            .collect(),
        ScanUniverse::ThemePool => state.market.subscriptions_for_user(user_id),
        ScanUniverse::FullMarket => state
            .market
            .list_quotes()
            .into_iter()
            .map(|quote| quote.symbol)
            .collect(),
    };

    Ok(normalize_symbols(symbols))
}

fn scan_symbol(
    state: &AppState,
    definition: &SkillDefinition,
    profile: &Option<mentor_coach::DisciplineProfile>,
    symbol: &str,
) -> Option<SkillScanMatch> {
    let spec = definition.compiled_spec.as_ref()?;
    let quote = state.market.get_quote(symbol);
    let mut reasons = Vec::new();
    let mut matched_indicators = Vec::new();

    for indicator in &spec.required_indicators {
        let latest_indicator =
            state
                .market
                .latest_indicator_for(symbol, *indicator, spec.timeframe.as_deref());
        let latest_signal =
            state
                .market
                .latest_signal_for(symbol, *indicator, spec.timeframe.as_deref());

        if !indicator_matches_spec(
            *indicator,
            &latest_indicator,
            &latest_signal,
            &spec.trigger_summary,
        ) {
            return None;
        }

        matched_indicators.push(indicator_label(*indicator).to_owned());
        if let Some(signal) = latest_signal {
            reasons.push(signal.summary);
        } else if let Some(value) = latest_indicator {
            reasons.push(format!("{} 指标已更新", indicator_label(*indicator)));
            reasons.push(format!(
                "{} 数值 {}",
                indicator_label(*indicator),
                value.value
            ));
        }
    }

    if let Some(quote) = &quote {
        reasons.push(format!("最新价 {}", quote.price));
        if quote.stale {
            reasons.push("行情缓存可能过期".into());
        }
    }

    let coach_fit_score = score_skill_match(profile.as_ref(), definition, quote.as_ref());
    Some(SkillScanMatch {
        symbol: symbol.to_owned(),
        summary: format!("{}；{}", spec.trigger_summary, reasons.join("；")),
        matched_indicators,
        coach_fit_score,
        reasons,
    })
}

fn indicator_matches_spec(
    indicator: IndicatorKind,
    latest_indicator: &Option<IndicatorValue>,
    latest_signal: &Option<DerivedSignal>,
    trigger_summary: &str,
) -> bool {
    let trigger_summary = trigger_summary.to_lowercase();
    if let Some(signal) = latest_signal {
        if trigger_summary.contains("golden cross") {
            return signal.summary.to_lowercase().contains("golden")
                || signal.summary.contains("金叉");
        }
        if trigger_summary.contains("ma20") {
            return signal.summary.to_lowercase().contains("ma20")
                || signal.summary.to_lowercase().contains("touch");
        }
        return true;
    }

    match indicator {
        IndicatorKind::Macd if trigger_summary.contains("golden cross") => false,
        _ => latest_indicator.is_some(),
    }
}

fn indicator_label(indicator: IndicatorKind) -> &'static str {
    match indicator {
        IndicatorKind::Ma20 => "MA20",
        IndicatorKind::Macd => "MACD",
        IndicatorKind::Rsi => "RSI",
        IndicatorKind::VolumeSpike => "VOLUME_SPIKE",
    }
}

fn score_skill_match(
    profile: Option<&mentor_coach::DisciplineProfile>,
    definition: &SkillDefinition,
    quote: Option<&QuoteSnapshot>,
) -> f32 {
    let mut score = 0.55_f32;
    let skill_text = format!("{} {}", definition.name, definition.prompt).to_lowercase();

    if let Some(profile) = profile {
        if profile
            .preferred_setups
            .iter()
            .any(|setup| skill_text.contains(&setup.setup_tag.to_lowercase()))
        {
            score += 0.25;
        }
        if !profile.risky_patterns.is_empty()
            && definition
                .risk_policy
                .eq_ignore_ascii_case("STRICT_COACHING")
        {
            score += 0.05;
        }
    }

    if quote.map(|item| item.stale).unwrap_or(false) {
        score -= 0.15;
    }

    score.clamp(0.0, 1.0)
}

fn normalize_symbols(symbols: Vec<String>) -> Vec<String> {
    let mut deduped = BTreeSet::new();
    for symbol in symbols {
        let normalized = symbol.trim().to_uppercase();
        if !normalized.is_empty() {
            deduped.insert(normalized);
        }
    }
    deduped.into_iter().collect()
}

fn json_error(status: StatusCode, message: String) -> axum::response::Response {
    (status, Json::<Value>(json!({ "error": message }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request};
    use mentor_agent_runtime::AgentRuntimeService;
    use mentor_inbox::InboxService;
    use mentor_memory::MemoryService;
    use rust_decimal::Decimal;
    use tower::util::ServiceExt;

    fn app() -> Router {
        let coach = Arc::new(CoachEngine::default());
        let watch = Arc::new(WatchService::default());
        let skill = Arc::new(SkillService::new());
        let market = Arc::new(QuoteCacheService::default());
        let memory = Arc::new(MemoryService::new());
        let trade = Arc::new(TradeService::default());
        let inbox = Arc::new(InboxService::new());
        let agent_runtime = Arc::new(AgentRuntimeService::new(
            coach.clone(),
            watch.clone(),
            skill.clone(),
            market.clone(),
            memory.clone(),
            trade.clone(),
            inbox.clone(),
        ));
        build_app(
            agent_runtime,
            coach,
            watch,
            skill,
            market,
            memory,
            trade,
            inbox,
        )
    }

    #[tokio::test]
    async fn health_endpoint_works() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn playground_route_serves_html() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/playground")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains("Trade Mentor Playground"));
        assert!(html.contains("LangGraph"));
        assert!(html.contains("流式调用 LangGraph"));
    }

    #[tokio::test]
    async fn ma20_watch_flow_subscribes_market_symbol() {
        let app = app();
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/watch/ma20")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1",
                            "symbol": "nvda",
                            "instrument_type": "STOCK",
                            "thesis": "等 MA20 回踩"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let subscription = app
            .oneshot(
                Request::builder()
                    .uri("/api/market/subscriptions/u1")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = to_bytes(subscription.into_body(), usize::MAX)
            .await
            .unwrap();
        let payload: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload["symbols"][0], "NVDA");
    }

    #[tokio::test]
    async fn list_watch_targets_can_include_market_overview() {
        let app = app();
        let _watch = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/watch/ma20")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1b",
                            "symbol": "nvda",
                            "instrument_type": "STOCK",
                            "thesis": "等 MA20 回踩"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _quote = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/market/quotes")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "symbol": "NVDA",
                            "instrument_type": "STOCK",
                            "price": "1000",
                            "quote_time": chrono::Utc::now().to_rfc3339(),
                            "source": "test",
                            "stale": false,
                            "fallback_used": false
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _signal = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/market/signals")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "symbol": "NVDA",
                            "indicator": "MA20",
                            "timeframe": "1d",
                            "summary": "price touched ma20 on daily",
                            "detected_at": chrono::Utc::now().to_rfc3339()
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/watch/targets/u1b?include_market=true")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload["overview"][0]["symbol"], "NVDA");
        assert_eq!(payload["overview"][0]["subscription_active"], true);
        assert_eq!(payload["overview"][0]["quote"]["symbol"], "NVDA");
        assert_eq!(
            payload["overview"][0]["latest_signals"][0]["indicator"],
            "MA20"
        );
    }

    #[tokio::test]
    async fn auto_evaluate_triggers_uses_cached_market_context() {
        let app = app();
        let _watch = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/watch/ma20")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1c",
                            "symbol": "nvda",
                            "instrument_type": "STOCK",
                            "thesis": "等 MA20 回踩"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _quote = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/market/quotes")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "symbol": "NVDA",
                            "instrument_type": "STOCK",
                            "price": "100.4",
                            "quote_time": chrono::Utc::now().to_rfc3339(),
                            "source": "test",
                            "stale": false,
                            "fallback_used": false
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _indicator = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/market/indicators")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "symbol": "NVDA",
                            "timeframe": "1d",
                            "indicator": "MA20",
                            "value": "100",
                            "as_of": chrono::Utc::now().to_rfc3339()
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/watch/triggers/auto-evaluate")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1c",
                            "symbol": "NVDA"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload["derived_input"]["price_touches_ma20"], true);
        assert_eq!(payload["hits"].as_array().unwrap().len(), 1);
        assert_eq!(payload["hits"][0]["reason"], "price_touches_ma20");
    }

    #[tokio::test]
    async fn trade_context_endpoint_returns_active_plan_and_recent_trade_state() {
        let app = app();

        let _plan = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/trade/plans")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1d",
                            "symbol": "NVDA",
                            "instrument_type": "STOCK",
                            "side": "LONG",
                            "planned_entry_price": "600",
                            "planned_stop_loss": "580",
                            "planned_take_profit": "645",
                            "setup_tag": "BREAKOUT"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _deviation_one = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/trade/deviations")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1d",
                            "symbol": "NVDA",
                            "setup_tag": "BREAKOUT",
                            "kind": "OVERRIDE_RISK",
                            "expected": "respect stop",
                            "actual": "override 1",
                            "severity": 40
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _deviation_two = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/trade/deviations")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1d",
                            "symbol": "NVDA",
                            "setup_tag": "BREAKOUT",
                            "kind": "OVERRIDE_RISK",
                            "expected": "respect stop",
                            "actual": "override 2",
                            "severity": 45
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _shadow = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/trade/shadow-outcomes")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1d",
                            "symbol": "NVDA",
                            "setup_tag": "BREAKOUT",
                            "actual_pnl_pct": "-5",
                            "shadow_pnl_pct": "3"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/trade/context/u1d/NVDA")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload["trade_context"]["symbol"], "NVDA");
        assert_eq!(payload["trade_context"]["active_plan"]["symbol"], "NVDA");
        assert_eq!(payload["trade_context"]["override_risk_streak"], 2);
        assert_eq!(
            payload["trade_context"]["recent_shadow_outcomes"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn coach_evaluate_auto_hydrates_trade_context() {
        let app = app();

        let _plan = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/trade/plans")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1e",
                            "symbol": "NVDA",
                            "instrument_type": "STOCK",
                            "side": "LONG",
                            "planned_entry_price": "620",
                            "planned_stop_loss": "600",
                            "planned_take_profit": "660",
                            "setup_tag": "BREAKOUT"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        for actual in ["override 1", "override 2"] {
            let _deviation = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/api/trade/deviations")
                        .method(Method::POST)
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({
                                "user_id": "u1e",
                                "symbol": "NVDA",
                                "setup_tag": "BREAKOUT",
                                "kind": "OVERRIDE_RISK",
                                "expected": "respect stop",
                                "actual": actual,
                                "severity": 35
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
        }

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/coach/evaluate")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u1e",
                            "symbol": "NVDA",
                            "intended_side": "LONG",
                            "requested_action": "open_position",
                            "entry_price": "620",
                            "take_profit": "660",
                            "setup_tag": "BREAKOUT",
                            "notes": "我准备追 NVDA"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload: Value = serde_json::from_slice(&body).unwrap();
        let reasons = payload["evaluation"]["intervention"]["challenge_reasons"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        assert!(reasons.contains(&"consecutive_risk_overrides"));
        assert!(!reasons.contains(&"missing_stop_loss"));
    }

    #[tokio::test]
    async fn record_buy_flow_creates_holding_and_profile() {
        let app = app();
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/record-buy")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u2",
                            "symbol": "nvda",
                            "instrument_type": "STOCK",
                            "quantity": "10",
                            "entry_price": "600",
                            "stop_loss": "580",
                            "take_profit": "630",
                            "setup_tag": "BREAKOUT"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let holdings = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/trade/holdings/u2")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let holdings_body = to_bytes(holdings.into_body(), usize::MAX).await.unwrap();
        let holdings_json: Value = serde_json::from_slice(&holdings_body).unwrap();
        assert_eq!(holdings_json["holdings"].as_array().unwrap().len(), 1);

        let profile = app
            .oneshot(
                Request::builder()
                    .uri("/api/coach/profile/u2")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(profile.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn skill_scan_returns_watchlist_match() {
        let app = app();
        let _watch = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/watch/ma20")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u3",
                            "symbol": "nvda",
                            "instrument_type": "STOCK",
                            "thesis": "回踩 ma20"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _quote = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/market/quotes")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "symbol": "NVDA",
                            "instrument_type": "STOCK",
                            "price": "1000",
                            "quote_time": chrono::Utc::now().to_rfc3339(),
                            "source": "test",
                            "stale": false,
                            "fallback_used": false
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let _indicator = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/market/indicators")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "symbol": "NVDA",
                            "timeframe": "1d",
                            "indicator": "MA20",
                            "value": Decimal::new(1, 0),
                            "as_of": chrono::Utc::now().to_rfc3339()
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let create = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/playbooks")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u3",
                            "name": "MA20 剧本",
                            "prompt": "新建一个交易剧本：MA20 提醒我"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = to_bytes(create.into_body(), usize::MAX).await.unwrap();
        let payload: Value = serde_json::from_slice(&body).unwrap();
        let skill_id = payload["skill_definition"]["skill_id"].as_str().unwrap();

        let scan = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/skills/{skill_id}/scan"))
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "user_id": "u3" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(scan.status(), StatusCode::OK);
        let scan_body = to_bytes(scan.into_body(), usize::MAX).await.unwrap();
        let scan_json: Value = serde_json::from_slice(&scan_body).unwrap();
        assert_eq!(scan_json["matches"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn memory_endpoints_record_and_summarize() {
        let app = app();
        let record = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/memory/ghosts")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u4",
                            "symbol": "tsla",
                            "summary": "追高后回撤很痛",
                            "pain_score": "5"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(record.status(), StatusCode::OK);

        let dna = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/memory/dna/u4")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dna.status(), StatusCode::OK);

        let summary = app
            .oneshot(
                Request::builder()
                    .uri("/api/memory/context/u4")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"evidence": ["manual note"]}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(summary.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn agent_runtime_message_endpoint_executes_playbook_flow() {
        let app = app();
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/agent/messages")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u5",
                            "message": "新建一个交易剧本：MACD 金叉提醒我",
                            "mode": "plan_then_act",
                            "context": { "name": "MACD Agent Playbook" }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            payload["result"]["intent"].as_str(),
            Some("create_playbook")
        );
    }

    #[tokio::test]
    async fn skill_history_endpoint_returns_runs() {
        let app = app();
        let create = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/playbooks")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u6",
                            "name": "History Playbook",
                            "prompt": "新建一个交易剧本：MACD 金叉提醒我"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create.status(), StatusCode::OK);

        let create_body = to_bytes(create.into_body(), usize::MAX).await.unwrap();
        let create_payload: Value = serde_json::from_slice(&create_body).unwrap();
        let skill_id = create_payload["skill_definition"]["skill_id"]
            .as_str()
            .unwrap();

        let run = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/skills/{skill_id}/run"))
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "symbol": "NVDA" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(run.status(), StatusCode::OK);

        let history = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/skills/{skill_id}/history"))
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(history.status(), StatusCode::OK);
        let history_body = to_bytes(history.into_body(), usize::MAX).await.unwrap();
        let history_payload: Value = serde_json::from_slice(&history_body).unwrap();
        assert_eq!(history_payload["history"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn state_snapshot_endpoint_round_trip_restores_data() {
        let app_one = app();
        let create_session = app_one
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/agent/sessions")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"user_id": "u7"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_session.status(), StatusCode::OK);
        let session_body = to_bytes(create_session.into_body(), usize::MAX)
            .await
            .unwrap();
        let session_payload: Value = serde_json::from_slice(&session_body).unwrap();
        let session_id = session_payload["session"]["session_id"].as_str().unwrap();

        let _message = app_one
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/agent/messages")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u7",
                            "session_id": session_id,
                            "message": "新建一个交易剧本：MA20 提醒我"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        let watch_flow = app_one
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/flows/watch/ma20")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "user_id": "u7",
                            "symbol": "AAPL",
                            "instrument_type": "STOCK",
                            "thesis": "等 MA20 回踩"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(watch_flow.status(), StatusCode::OK);

        let export = app_one
            .oneshot(
                Request::builder()
                    .uri("/api/state/snapshot")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(export.status(), StatusCode::OK);
        let export_body = to_bytes(export.into_body(), usize::MAX).await.unwrap();
        let export_payload: Value = serde_json::from_slice(&export_body).unwrap();
        let snapshot = export_payload["snapshot"].clone();

        let app_two = app();
        let import = app_two
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/state/snapshot")
                    .method(Method::POST)
                    .header("content-type", "application/json")
                    .body(Body::from(snapshot.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(import.status(), StatusCode::OK);

        let restored_watch = app_two
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/watch/targets/u7")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(restored_watch.status(), StatusCode::OK);
        let restored_watch_body = to_bytes(restored_watch.into_body(), usize::MAX)
            .await
            .unwrap();
        let restored_watch_payload: Value = serde_json::from_slice(&restored_watch_body).unwrap();
        assert!(
            !restored_watch_payload["watch_targets"]
                .as_array()
                .unwrap()
                .is_empty()
        );

        let restored_session = app_two
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/agent/sessions/u7/{session_id}"))
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(restored_session.status(), StatusCode::OK);

        let restored_skills = app_two
            .oneshot(
                Request::builder()
                    .uri("/api/skills/u7")
                    .method(Method::GET)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(restored_skills.status(), StatusCode::OK);
        let restored_skills_body = to_bytes(restored_skills.into_body(), usize::MAX)
            .await
            .unwrap();
        let restored_skills_payload: Value = serde_json::from_slice(&restored_skills_body).unwrap();
        assert!(
            !restored_skills_payload["skills"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
