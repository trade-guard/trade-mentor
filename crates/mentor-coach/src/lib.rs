use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Duration, Utc};
use mentor_core::{EventEnvelope, MentorError, MentorResult, PositionSide, UserId, utc_now};
use mentor_trade::{
    HoldingDraft, HoldingLot, PlanDeviation, PlanDeviationKind, ShadowOutcome,
    TradeContextSnapshot, TradePlan,
};
use mentor_watch::WatchIntent;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchTargetChange {
    Added,
    Updated,
    Removed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BehaviorEvent {
    InteractionCaptured {
        thread_id: Option<String>,
        message: String,
        detected_intent: Option<String>,
        symbol: Option<String>,
        setup_tag: Option<String>,
    },
    WatchTargetChanged {
        symbol: String,
        change: WatchTargetChange,
        intent: Option<WatchIntent>,
    },
    TradePlanCreated {
        plan: TradePlan,
    },
    TradePlanUpdated {
        plan: TradePlan,
    },
    TradePlanCancelled {
        plan_id: Uuid,
        symbol: String,
    },
    HoldingDraftCreated {
        draft: HoldingDraft,
    },
    HoldingCommitted {
        lot: HoldingLot,
    },
    TradeExecuted {
        symbol: String,
        side: PositionSide,
        entry_price: Decimal,
        quantity: Decimal,
        stop_loss: Option<Decimal>,
        take_profit: Option<Decimal>,
        setup_tag: Option<String>,
    },
    ShadowOrderClosed {
        outcome: ShadowOutcome,
    },
    TradeExecutedReported {
        symbol: String,
        actual_pnl_pct: Decimal,
    },
    PlanDeviationDetected {
        deviation: PlanDeviation,
    },
    AlertTriggered {
        symbol: String,
        trigger_summary: String,
    },
    SkillPublished {
        skill_id: Uuid,
        name: String,
        setup_tag: Option<String>,
        trigger_summary: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeEpisode {
    pub episode_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub side: Option<PositionSide>,
    pub setup_tag: Option<String>,
    pub plan_id: Option<Uuid>,
    pub planned_entry_price: Option<Decimal>,
    pub planned_stop_loss: Option<Decimal>,
    pub planned_take_profit: Option<Decimal>,
    pub actual_entry_price: Option<Decimal>,
    pub actual_stop_loss: Option<Decimal>,
    pub actual_take_profit: Option<Decimal>,
    pub actual_pnl_pct: Option<Decimal>,
    pub shadow_pnl_pct: Option<Decimal>,
    pub deviation_kinds: Vec<PlanDeviationKind>,
    pub notes: Vec<String>,
    pub started_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}

impl TradeEpisode {
    fn new(user_id: UserId, symbol: String) -> Self {
        Self {
            episode_id: Uuid::new_v4(),
            user_id,
            symbol,
            side: None,
            setup_tag: None,
            plan_id: None,
            planned_entry_price: None,
            planned_stop_loss: None,
            planned_take_profit: None,
            actual_entry_price: None,
            actual_stop_loss: None,
            actual_take_profit: None,
            actual_pnl_pct: None,
            shadow_pnl_pct: None,
            deviation_kinds: Vec::new(),
            notes: Vec::new(),
            started_at: utc_now(),
            closed_at: None,
        }
    }

    fn estimated_plan_outcome_pct(&self) -> Option<Decimal> {
        let entry = self.actual_entry_price.or(self.planned_entry_price)?;
        let take_profit = self.planned_take_profit.or(self.actual_take_profit)?;
        pct_distance(self.side.unwrap_or(PositionSide::Long), entry, take_profit)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupStat {
    pub setup_tag: String,
    pub appearances: u32,
    pub win_rate_pct: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternStat {
    pub pattern: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileInsight {
    pub summary: String,
    pub evidence: Vec<String>,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisciplineProfile {
    pub user_id: UserId,
    pub analyzed_event_count: usize,
    pub episode_count: usize,
    pub typical_stop_loss_pct: Option<Decimal>,
    pub typical_take_profit_pct: Option<Decimal>,
    pub preferred_setups: Vec<SetupStat>,
    pub risky_patterns: Vec<PatternStat>,
    pub emotional_weaknesses: Vec<String>,
    pub profile_timeline: Vec<ProfileInsight>,
    pub last_updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarityCase {
    pub episode_id: Uuid,
    pub symbol: String,
    pub setup_tag: Option<String>,
    pub similarity_score: f32,
    pub summary: String,
    pub matched_reasons: Vec<String>,
    pub actual_pnl_pct: Option<Decimal>,
    pub shadow_pnl_pct: Option<Decimal>,
    pub plan_outcome_pct: Option<Decimal>,
    pub deviation_patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BestAlternative {
    Actual,
    Plan,
    Shadow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CounterfactualRecord {
    pub actual_outcome_pct: Option<Decimal>,
    pub plan_outcome_pct: Option<Decimal>,
    pub shadow_outcome_pct: Option<Decimal>,
    pub best_alternative: BestAlternative,
    pub delta_vs_best_pct: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeReason {
    MissingStopLoss,
    StopLossTooWide,
    TakeProfitTooTight,
    RepeatingHighLossPattern,
    ShadowBeatsActual,
    ConsecutiveRiskOverrides,
    ConflictsWithActivePlan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InterventionLevel {
    Info,
    Warn,
    Challenge,
    Redirect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoachingInterventionStatus {
    Draft,
    Shown,
    Acknowledged,
    Overridden,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowAlternative {
    pub suggestion: String,
    pub rationale: String,
    pub position_scale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoachingIntervention {
    pub intervention_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub level: InterventionLevel,
    pub challenge_reasons: Vec<ChallengeReason>,
    pub headline: String,
    pub message: String,
    pub similarity_cases: Vec<SimilarityCase>,
    pub counterfactual: Option<CounterfactualRecord>,
    pub shadow_alternative: Option<ShadowAlternative>,
    pub requires_confirmation: bool,
    pub status: CoachingInterventionStatus,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentActionEvaluationRequest {
    pub user_id: UserId,
    pub symbol: String,
    pub intended_side: PositionSide,
    pub requested_action: String,
    pub entry_price: Option<Decimal>,
    pub stop_loss: Option<Decimal>,
    pub take_profit: Option<Decimal>,
    pub setup_tag: Option<String>,
    pub notes: Option<String>,
    pub trade_context: Option<TradeContextSnapshot>,
    #[serde(default)]
    pub override_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionEvaluation {
    pub profile: DisciplineProfile,
    pub similarity_cases: Vec<SimilarityCase>,
    pub counterfactual: Option<CounterfactualRecord>,
    pub intervention: Option<CoachingIntervention>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoachHistory {
    pub user_id: UserId,
    pub events: Vec<EventEnvelope<BehaviorEvent>>,
    pub active_episodes: Vec<TradeEpisode>,
    pub completed_episodes: Vec<TradeEpisode>,
    pub interventions: Vec<CoachingIntervention>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct CoachRepository {
    events_by_user: HashMap<String, Vec<EventEnvelope<BehaviorEvent>>>,
    active_episodes: HashMap<String, TradeEpisode>,
    completed_episodes: HashMap<String, Vec<TradeEpisode>>,
    profiles: HashMap<String, DisciplineProfile>,
    interventions: HashMap<String, Vec<CoachingIntervention>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoachSnapshot {
    repository: CoachRepository,
}

#[derive(Debug, Clone, Default)]
pub struct EventIngestor;

#[derive(Debug, Clone, Default)]
pub struct EpisodeBuilder;

#[derive(Debug, Clone, Default)]
pub struct ProfileLearner;

#[derive(Debug, Clone, Default)]
pub struct SimilarityRetriever;

#[derive(Debug, Clone, Default)]
pub struct CounterfactualEngine;

#[derive(Debug, Clone, Default)]
pub struct InterventionPolicy;

#[derive(Debug, Clone)]
pub struct CoachEngine {
    repo: Arc<RwLock<CoachRepository>>,
    event_ingestor: EventIngestor,
    episode_builder: EpisodeBuilder,
    profile_learner: ProfileLearner,
    similarity_retriever: SimilarityRetriever,
    counterfactual_engine: CounterfactualEngine,
    intervention_policy: InterventionPolicy,
}

const INTERVENTION_REPEAT_COOLDOWN_MINUTES: i64 = 30;

impl Default for CoachEngine {
    fn default() -> Self {
        Self {
            repo: Arc::new(RwLock::new(CoachRepository::default())),
            event_ingestor: EventIngestor,
            episode_builder: EpisodeBuilder,
            profile_learner: ProfileLearner,
            similarity_retriever: SimilarityRetriever,
            counterfactual_engine: CounterfactualEngine,
            intervention_policy: InterventionPolicy,
        }
    }
}

impl CoachEngine {
    pub fn take_snapshot(&self) -> MentorResult<CoachSnapshot> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
        Ok(CoachSnapshot {
            repository: repo.clone(),
        })
    }

    pub fn restore_snapshot(&self, snapshot: CoachSnapshot) -> MentorResult<()> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
        *repo = snapshot.repository;
        Ok(())
    }

    pub fn ingest_event(
        &self,
        user_id: impl Into<UserId>,
        event: BehaviorEvent,
    ) -> MentorResult<DisciplineProfile> {
        let user_id = user_id.into();
        let envelope = self.event_ingestor.capture(user_id.clone(), event);
        let key = user_id.0.clone();

        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
        repo.events_by_user
            .entry(key.clone())
            .or_default()
            .push(envelope.clone());

        self.episode_builder.apply(&mut repo, &envelope);

        let profile = self.profile_learner.learn(
            user_id,
            repo.events_by_user
                .get(&key)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            repo.active_episodes
                .values()
                .filter(|episode| episode.user_id.0 == key)
                .cloned()
                .collect::<Vec<_>>()
                .as_slice(),
            repo.completed_episodes
                .get(&key)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
        );

        repo.profiles.insert(key, profile.clone());
        Ok(profile)
    }

    pub fn get_discipline_profile(&self, user_id: &UserId) -> MentorResult<DisciplineProfile> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
        repo.profiles
            .get(&user_id.0)
            .cloned()
            .ok_or_else(|| MentorError::NotFound(format!("discipline profile for {}", user_id.0)))
    }

    pub fn find_similarity_cases(
        &self,
        request: &CurrentActionEvaluationRequest,
    ) -> MentorResult<Vec<SimilarityCase>> {
        let resolved_request = hydrate_request_from_trade_context(request);
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
        let episodes = repo
            .completed_episodes
            .get(&request.user_id.0)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        Ok(self
            .similarity_retriever
            .find(&resolved_request, episodes)
            .into_iter()
            .take(3)
            .collect())
    }

    pub fn evaluate_current_action(
        &self,
        request: &CurrentActionEvaluationRequest,
    ) -> MentorResult<ActionEvaluation> {
        let profile = self
            .get_discipline_profile(&request.user_id)
            .unwrap_or_else(|_| DisciplineProfile {
                user_id: request.user_id.clone(),
                analyzed_event_count: 0,
                episode_count: 0,
                typical_stop_loss_pct: None,
                typical_take_profit_pct: None,
                preferred_setups: Vec::new(),
                risky_patterns: Vec::new(),
                emotional_weaknesses: Vec::new(),
                profile_timeline: Vec::new(),
                last_updated_at: utc_now(),
            });

        let resolved_request = hydrate_request_from_trade_context(request);
        let similarity_cases = self.find_similarity_cases(&resolved_request)?;
        let counterfactual = self
            .counterfactual_engine
            .build(resolved_request.trade_context.as_ref(), &similarity_cases);
        let intervention = self.intervention_policy.build_intervention(
            request,
            &resolved_request,
            &profile,
            &similarity_cases,
            counterfactual.as_ref(),
        );

        let intervention = if let Some(intervention) = intervention {
            let mut repo = self
                .repo
                .write()
                .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
            self.resolve_intervention_delivery(&mut repo, &request.user_id, intervention)?
        } else {
            None
        };

        Ok(ActionEvaluation {
            profile,
            similarity_cases,
            counterfactual,
            intervention,
        })
    }

    pub fn build_coaching_intervention(
        &self,
        request: &CurrentActionEvaluationRequest,
    ) -> MentorResult<Option<CoachingIntervention>> {
        Ok(self.evaluate_current_action(request)?.intervention)
    }

    pub fn get_history(&self, user_id: &UserId) -> MentorResult<CoachHistory> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
        let user_key = user_id.0.clone();

        Ok(CoachHistory {
            user_id: user_id.clone(),
            events: repo
                .events_by_user
                .get(&user_key)
                .cloned()
                .unwrap_or_default(),
            active_episodes: repo
                .active_episodes
                .values()
                .filter(|episode| episode.user_id.0 == user_key)
                .cloned()
                .collect(),
            completed_episodes: repo
                .completed_episodes
                .get(&user_key)
                .cloned()
                .unwrap_or_default(),
            interventions: repo
                .interventions
                .get(&user_key)
                .cloned()
                .unwrap_or_default(),
        })
    }

    pub fn update_intervention_status(
        &self,
        user_id: &UserId,
        intervention_id: Uuid,
        status: CoachingInterventionStatus,
    ) -> MentorResult<CoachingIntervention> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("coach repository lock poisoned".into()))?;
        let interventions = repo
            .interventions
            .get_mut(&user_id.0)
            .ok_or_else(|| MentorError::NotFound(format!("interventions for {}", user_id.0)))?;
        let intervention = interventions
            .iter_mut()
            .find(|item| item.intervention_id == intervention_id)
            .ok_or_else(|| MentorError::NotFound(format!("intervention {}", intervention_id)))?;
        intervention.status = status;
        Ok(intervention.clone())
    }

    fn resolve_intervention_delivery(
        &self,
        repo: &mut CoachRepository,
        user_id: &UserId,
        mut candidate: CoachingIntervention,
    ) -> MentorResult<Option<CoachingIntervention>> {
        let interventions = repo.interventions.entry(user_id.0.clone()).or_default();

        if let Some(existing) = interventions.iter_mut().rev().find(|existing| {
            same_intervention_signature(existing, &candidate)
                && within_intervention_cooldown(existing.generated_at, candidate.generated_at)
        }) {
            return Ok(match existing.status {
                CoachingInterventionStatus::Draft | CoachingInterventionStatus::Shown => {
                    existing.status = CoachingInterventionStatus::Shown;
                    Some(existing.clone())
                }
                CoachingInterventionStatus::Acknowledged
                | CoachingInterventionStatus::Overridden => None,
            });
        }

        candidate.status = CoachingInterventionStatus::Shown;
        interventions.push(candidate.clone());
        Ok(Some(candidate))
    }
}

impl EventIngestor {
    fn capture(&self, user_id: UserId, payload: BehaviorEvent) -> EventEnvelope<BehaviorEvent> {
        EventEnvelope::new(user_id, payload)
    }
}

impl EpisodeBuilder {
    fn apply(&self, repo: &mut CoachRepository, envelope: &EventEnvelope<BehaviorEvent>) {
        let user_key = envelope.user_id.0.clone();

        match &envelope.payload {
            BehaviorEvent::TradePlanCreated { plan } | BehaviorEvent::TradePlanUpdated { plan } => {
                let key = episode_key(&user_key, &plan.symbol);
                let episode = repo.active_episodes.entry(key).or_insert_with(|| {
                    TradeEpisode::new(envelope.user_id.clone(), plan.symbol.clone())
                });
                episode.side = Some(plan.side);
                episode.plan_id = Some(plan.plan_id);
                episode.setup_tag = plan.setup_tag.clone();
                episode.planned_entry_price = Some(plan.planned_entry_price);
                episode.planned_stop_loss = plan.planned_stop_loss;
                episode.planned_take_profit = plan.planned_take_profit;
                episode.notes.push("trade plan observed".into());
            }
            BehaviorEvent::TradePlanCancelled { symbol, .. } => {
                repo.active_episodes.remove(&episode_key(&user_key, symbol));
            }
            BehaviorEvent::HoldingDraftCreated { draft } => {
                let key = episode_key(&user_key, &draft.symbol);
                let episode = repo.active_episodes.entry(key).or_insert_with(|| {
                    TradeEpisode::new(envelope.user_id.clone(), draft.symbol.clone())
                });
                episode.side = Some(draft.side);
                episode.setup_tag = draft.setup_tag.clone();
                episode.actual_stop_loss = draft.stop_loss;
                episode.actual_take_profit = draft.take_profit;
                episode.notes.push("holding draft captured".into());
            }
            BehaviorEvent::HoldingCommitted { lot } => {
                let key = episode_key(&user_key, &lot.symbol);
                let episode = repo.active_episodes.entry(key).or_insert_with(|| {
                    TradeEpisode::new(envelope.user_id.clone(), lot.symbol.clone())
                });
                episode.side = Some(lot.side);
                episode.setup_tag = lot.setup_tag.clone();
                episode.actual_entry_price = Some(lot.entry_price);
                episode.actual_stop_loss = lot.stop_loss;
                episode.actual_take_profit = lot.take_profit;
                episode.notes.push("holding committed".into());
            }
            BehaviorEvent::TradeExecuted {
                symbol,
                side,
                entry_price,
                stop_loss,
                take_profit,
                setup_tag,
                ..
            } => {
                let key = episode_key(&user_key, symbol);
                let episode = repo
                    .active_episodes
                    .entry(key)
                    .or_insert_with(|| TradeEpisode::new(envelope.user_id.clone(), symbol.clone()));
                episode.side = Some(*side);
                episode.setup_tag = setup_tag.clone();
                episode.actual_entry_price = Some(*entry_price);
                episode.actual_stop_loss = *stop_loss;
                episode.actual_take_profit = *take_profit;
            }
            BehaviorEvent::PlanDeviationDetected { deviation } => {
                let key = episode_key(&user_key, &deviation.symbol);
                let episode = repo.active_episodes.entry(key).or_insert_with(|| {
                    TradeEpisode::new(envelope.user_id.clone(), deviation.symbol.clone())
                });
                if episode.setup_tag.is_none() {
                    episode.setup_tag = deviation.setup_tag.clone();
                }
                episode.deviation_kinds.push(deviation.kind.clone());
                episode.notes.push(format!(
                    "deviation {} observed",
                    deviation_label(&deviation.kind)
                ));
            }
            BehaviorEvent::ShadowOrderClosed { outcome } => {
                let key = episode_key(&user_key, &outcome.symbol);
                let mut episode = repo.active_episodes.remove(&key).unwrap_or_else(|| {
                    TradeEpisode::new(envelope.user_id.clone(), outcome.symbol.clone())
                });
                if episode.setup_tag.is_none() {
                    episode.setup_tag = outcome.setup_tag.clone();
                }
                episode.actual_pnl_pct = outcome.actual_pnl_pct;
                episode.shadow_pnl_pct = outcome.shadow_pnl_pct;
                episode.closed_at = Some(outcome.closed_at);
                repo.completed_episodes
                    .entry(user_key)
                    .or_default()
                    .push(episode);
            }
            BehaviorEvent::TradeExecutedReported {
                symbol,
                actual_pnl_pct,
            } => {
                if let Some(episode) = repo
                    .active_episodes
                    .get_mut(&episode_key(&user_key, symbol))
                {
                    episode.actual_pnl_pct = Some(*actual_pnl_pct);
                }
            }
            BehaviorEvent::InteractionCaptured {
                symbol: Some(symbol),
                message,
                ..
            } => {
                let key = episode_key(&user_key, symbol);
                if let Some(episode) = repo.active_episodes.get_mut(&key) {
                    episode.notes.push(message.clone());
                }
            }
            BehaviorEvent::InteractionCaptured { symbol: None, .. }
            | BehaviorEvent::WatchTargetChanged { .. }
            | BehaviorEvent::AlertTriggered { .. }
            | BehaviorEvent::SkillPublished { .. } => {}
        }
    }
}

impl ProfileLearner {
    fn learn(
        &self,
        user_id: UserId,
        events: &[EventEnvelope<BehaviorEvent>],
        active_episodes: &[TradeEpisode],
        completed_episodes: &[TradeEpisode],
    ) -> DisciplineProfile {
        let mut stop_values = Vec::new();
        let mut take_values = Vec::new();
        let mut setup_aggregate: HashMap<String, (u32, u32)> = HashMap::new();
        let mut pattern_aggregate: HashMap<String, u32> = HashMap::new();

        for episode in active_episodes.iter().chain(completed_episodes.iter()) {
            if let (Some(side), Some(entry), Some(stop)) = (
                episode.side,
                episode.actual_entry_price,
                episode.actual_stop_loss,
            ) {
                if let Some(value) = pct_distance(side, entry, stop) {
                    stop_values.push(value);
                }
            }

            if let (Some(side), Some(entry), Some(take)) = (
                episode.side,
                episode.actual_entry_price,
                episode.actual_take_profit,
            ) {
                if let Some(value) = pct_distance(side, entry, take) {
                    take_values.push(value);
                }
            }

            if let Some(setup_tag) = episode.setup_tag.clone() {
                let entry = setup_aggregate.entry(setup_tag).or_insert((0, 0));
                entry.0 += 1;
                let pnl = episode.actual_pnl_pct.or(episode.shadow_pnl_pct);
                if pnl.unwrap_or(Decimal::ZERO) > Decimal::ZERO {
                    entry.1 += 1;
                }
            }

            for deviation in &episode.deviation_kinds {
                *pattern_aggregate
                    .entry(deviation_label(deviation).to_owned())
                    .or_insert(0) += 1;
            }
        }

        let preferred_setups = top_setup_stats(setup_aggregate);
        let risky_patterns = top_pattern_stats(pattern_aggregate);
        let emotional_weaknesses = derive_emotional_weaknesses(&risky_patterns);

        let mut profile_timeline = Vec::new();
        if let Some(stop_loss) = average(stop_values.clone()) {
            profile_timeline.push(ProfileInsight {
                summary: format!("系统识别到你的典型止损区间约为 {}%", stop_loss.round_dp(2)),
                evidence: vec!["来自已提交持仓和已关闭 episode".into()],
                generated_at: utc_now(),
            });
        }

        if let Some(setup) = preferred_setups.first() {
            profile_timeline.push(ProfileInsight {
                summary: format!(
                    "你当前最稳定的 setup 是 {}，历史胜率约 {}%",
                    setup.setup_tag,
                    setup.win_rate_pct.round_dp(2)
                ),
                evidence: vec!["来自已关闭 episode 的表现统计".into()],
                generated_at: utc_now(),
            });
        }

        DisciplineProfile {
            user_id,
            analyzed_event_count: events.len(),
            episode_count: active_episodes.len() + completed_episodes.len(),
            typical_stop_loss_pct: average(stop_values),
            typical_take_profit_pct: average(take_values),
            preferred_setups,
            risky_patterns,
            emotional_weaknesses,
            profile_timeline,
            last_updated_at: utc_now(),
        }
    }
}

impl SimilarityRetriever {
    fn find(
        &self,
        request: &CurrentActionEvaluationRequest,
        completed_episodes: &[TradeEpisode],
    ) -> Vec<SimilarityCase> {
        let mut cases = completed_episodes
            .iter()
            .filter_map(|episode| {
                let mut score = 0.0f32;
                let mut reasons = Vec::new();

                if episode.symbol == request.symbol {
                    score += 0.30;
                    reasons.push("same_symbol".into());
                }

                if episode.setup_tag.is_some() && episode.setup_tag == request.setup_tag {
                    score += 0.45;
                    reasons.push("same_setup".into());
                }

                if request.stop_loss.is_none() && episode.actual_stop_loss.is_none() {
                    score += 0.15;
                    reasons.push("both_without_stop_loss".into());
                }

                if request
                    .notes
                    .as_ref()
                    .is_some_and(|notes| notes.to_lowercase().contains("追"))
                    && episode
                        .deviation_kinds
                        .iter()
                        .any(|kind| matches!(kind, PlanDeviationKind::ChasingHigh))
                {
                    score += 0.10;
                    reasons.push("chasing_high_memory".into());
                }

                if score < 0.20 {
                    return None;
                }

                Some(SimilarityCase {
                    episode_id: episode.episode_id,
                    symbol: episode.symbol.clone(),
                    setup_tag: episode.setup_tag.clone(),
                    similarity_score: score,
                    summary: format!(
                        "历史上你在 {} 的相似情境里做过一次 {} 操作",
                        episode.symbol,
                        episode
                            .setup_tag
                            .clone()
                            .unwrap_or_else(|| "未标注 setup".into())
                    ),
                    matched_reasons: reasons,
                    actual_pnl_pct: episode.actual_pnl_pct,
                    shadow_pnl_pct: episode.shadow_pnl_pct,
                    plan_outcome_pct: episode.estimated_plan_outcome_pct(),
                    deviation_patterns: episode
                        .deviation_kinds
                        .iter()
                        .map(|kind| deviation_label(kind).to_owned())
                        .collect(),
                })
            })
            .collect::<Vec<_>>();

        cases.sort_by(|left, right| right.similarity_score.total_cmp(&left.similarity_score));
        cases
    }
}

impl CounterfactualEngine {
    fn build(
        &self,
        trade_context: Option<&TradeContextSnapshot>,
        cases: &[SimilarityCase],
    ) -> Option<CounterfactualRecord> {
        if let Some(context) = trade_context {
            let plan_outcome_pct = context
                .active_plan
                .as_ref()
                .and_then(estimated_plan_outcome_pct_from_plan);
            if let Some(outcome) = context.recent_shadow_outcomes.first() {
                if outcome.actual_pnl_pct.is_some()
                    || outcome.shadow_pnl_pct.is_some()
                    || plan_outcome_pct.is_some()
                {
                    return build_counterfactual_record(
                        outcome.actual_pnl_pct,
                        plan_outcome_pct,
                        outcome.shadow_pnl_pct,
                    );
                }
            }
        }

        let best = cases.iter().find(|case| {
            case.actual_pnl_pct.is_some()
                || case.plan_outcome_pct.is_some()
                || case.shadow_pnl_pct.is_some()
        })?;

        build_counterfactual_record(
            best.actual_pnl_pct,
            best.plan_outcome_pct,
            best.shadow_pnl_pct,
        )
    }
}

impl InterventionPolicy {
    fn build_intervention(
        &self,
        request: &CurrentActionEvaluationRequest,
        resolved_request: &CurrentActionEvaluationRequest,
        profile: &DisciplineProfile,
        cases: &[SimilarityCase],
        counterfactual: Option<&CounterfactualRecord>,
    ) -> Option<CoachingIntervention> {
        let mut reasons = Vec::new();

        if resolved_request.stop_loss.is_none() {
            reasons.push(ChallengeReason::MissingStopLoss);
        }

        if let (Some(typical), Some(entry), Some(stop)) = (
            profile.typical_stop_loss_pct,
            resolved_request.entry_price,
            resolved_request.stop_loss,
        ) {
            if let Some(stop_pct) = pct_distance(resolved_request.intended_side, entry, stop) {
                if stop_pct > typical * Decimal::from(2u32) {
                    reasons.push(ChallengeReason::StopLossTooWide);
                }
            }
        }

        if let (Some(typical), Some(entry), Some(take)) = (
            profile.typical_take_profit_pct,
            resolved_request.entry_price,
            resolved_request.take_profit,
        ) {
            if let Some(take_pct) = pct_distance(resolved_request.intended_side, entry, take) {
                if take_pct < typical / Decimal::from(2u32) {
                    reasons.push(ChallengeReason::TakeProfitTooTight);
                }
            }
        }

        let context_repeats_loss_pattern = request.trade_context.as_ref().is_some_and(|context| {
            context
                .recent_shadow_outcomes
                .iter()
                .take(3)
                .any(|outcome| {
                    outcome.actual_pnl_pct.unwrap_or(Decimal::ZERO) <= Decimal::from(-5i32)
                })
                || context.recent_deviations.iter().take(3).any(|deviation| {
                    matches!(
                        deviation.kind,
                        PlanDeviationKind::ChasingHigh
                            | PlanDeviationKind::RevengeTrade
                            | PlanDeviationKind::OverrideRisk
                    )
                })
        });
        if context_repeats_loss_pattern
            || cases.iter().any(|case| {
                case.actual_pnl_pct.unwrap_or(Decimal::ZERO) <= Decimal::from(-5i32)
                    || case
                        .deviation_patterns
                        .iter()
                        .any(|pattern| pattern == "CHASING_HIGH")
            })
        {
            reasons.push(ChallengeReason::RepeatingHighLossPattern);
        }

        if counterfactual
            .and_then(|value| value.delta_vs_best_pct)
            .is_some_and(|delta| delta >= Decimal::from(5u32))
        {
            reasons.push(ChallengeReason::ShadowBeatsActual);
        }

        if resolved_request.override_count >= 2 {
            reasons.push(ChallengeReason::ConsecutiveRiskOverrides);
        }

        if request
            .trade_context
            .as_ref()
            .and_then(|context| context.active_plan.as_ref())
            .is_some_and(|plan| request_conflicts_with_active_plan(request, plan))
        {
            reasons.push(ChallengeReason::ConflictsWithActivePlan);
        }

        if reasons.is_empty() {
            return None;
        }

        let level = if reasons.iter().any(|reason| {
            matches!(
                reason,
                ChallengeReason::MissingStopLoss
                    | ChallengeReason::RepeatingHighLossPattern
                    | ChallengeReason::ConsecutiveRiskOverrides
                    | ChallengeReason::ConflictsWithActivePlan
            )
        }) {
            InterventionLevel::Challenge
        } else if reasons.contains(&ChallengeReason::ShadowBeatsActual) {
            InterventionLevel::Redirect
        } else {
            InterventionLevel::Warn
        };

        let headline = match level {
            InterventionLevel::Challenge => "先别急，这次动作很像你以前最容易亏的那类".to_owned(),
            InterventionLevel::Redirect => "先切到影子方案更合适".to_owned(),
            InterventionLevel::Warn => "这次参数正在偏离你历史上更有效的区间".to_owned(),
            InterventionLevel::Info => "普通提醒".to_owned(),
        };

        let message = format!(
            "系统结合你的纪律画像、相似历史案例和影子对比，识别到 {} 个需要先处理的风险点。",
            reasons.len()
        );

        let shadow_alternative = if matches!(
            level,
            InterventionLevel::Challenge | InterventionLevel::Redirect
        ) {
            Some(ShadowAlternative {
                suggestion: "先生成一个影子方案，再决定是否正式建仓".into(),
                rationale: "你的历史记录显示，在相似 setup 下先用影子单验证纪律，结果显著优于直接实盘冲动进场。".into(),
                position_scale: "33% starter size".into(),
            })
        } else {
            None
        };

        Some(CoachingIntervention {
            intervention_id: Uuid::new_v4(),
            user_id: request.user_id.clone(),
            symbol: request.symbol.clone(),
            level,
            challenge_reasons: reasons,
            headline,
            message,
            similarity_cases: cases.iter().take(3).cloned().collect(),
            counterfactual: counterfactual.cloned(),
            shadow_alternative,
            requires_confirmation: matches!(
                level,
                InterventionLevel::Challenge | InterventionLevel::Redirect
            ),
            status: CoachingInterventionStatus::Draft,
            generated_at: utc_now(),
        })
    }
}

fn hydrate_request_from_trade_context(
    request: &CurrentActionEvaluationRequest,
) -> CurrentActionEvaluationRequest {
    let mut resolved = request.clone();
    if let Some(context) = &request.trade_context {
        let active_plan = context.active_plan.as_ref();
        let latest_draft = context.open_drafts.first();
        let latest_holding = context.holdings.first();

        if resolved.entry_price.is_none() {
            resolved.entry_price = active_plan
                .map(|plan| plan.planned_entry_price)
                .or_else(|| latest_draft.and_then(|draft| draft.entry_price))
                .or_else(|| latest_holding.map(|holding| holding.entry_price));
        }

        if resolved.stop_loss.is_none() {
            resolved.stop_loss = active_plan
                .and_then(|plan| plan.planned_stop_loss)
                .or_else(|| latest_draft.and_then(|draft| draft.stop_loss))
                .or_else(|| latest_holding.and_then(|holding| holding.stop_loss));
        }

        if resolved.take_profit.is_none() {
            resolved.take_profit = active_plan
                .and_then(|plan| plan.planned_take_profit)
                .or_else(|| latest_draft.and_then(|draft| draft.take_profit))
                .or_else(|| latest_holding.and_then(|holding| holding.take_profit));
        }

        if resolved.setup_tag.is_none() {
            resolved.setup_tag = active_plan
                .and_then(|plan| plan.setup_tag.clone())
                .or_else(|| latest_draft.and_then(|draft| draft.setup_tag.clone()))
                .or_else(|| latest_holding.and_then(|holding| holding.setup_tag.clone()));
        }

        resolved.override_count = resolved.override_count.max(context.override_risk_streak);
    }

    resolved
}

fn build_counterfactual_record(
    actual: Option<Decimal>,
    plan: Option<Decimal>,
    shadow: Option<Decimal>,
) -> Option<CounterfactualRecord> {
    let baseline = actual.or(plan).or(shadow)?;
    let (best_alternative, best_value) = [
        actual.map(|value| (BestAlternative::Actual, value)),
        plan.map(|value| (BestAlternative::Plan, value)),
        shadow.map(|value| (BestAlternative::Shadow, value)),
    ]
    .into_iter()
    .flatten()
    .max_by(|left, right| left.1.cmp(&right.1))?;

    Some(CounterfactualRecord {
        actual_outcome_pct: actual,
        plan_outcome_pct: plan,
        shadow_outcome_pct: shadow,
        best_alternative,
        delta_vs_best_pct: Some(best_value - baseline),
    })
}

fn estimated_plan_outcome_pct_from_plan(plan: &TradePlan) -> Option<Decimal> {
    let take_profit = plan.planned_take_profit?;
    pct_distance(plan.side, plan.planned_entry_price, take_profit)
}

fn request_conflicts_with_active_plan(
    request: &CurrentActionEvaluationRequest,
    active_plan: &TradePlan,
) -> bool {
    if request.intended_side != active_plan.side {
        return true;
    }

    if request
        .entry_price
        .is_some_and(|entry_price| entry_price != active_plan.planned_entry_price)
    {
        return true;
    }

    if request
        .stop_loss
        .zip(active_plan.planned_stop_loss)
        .is_some_and(|(requested, planned)| requested != planned)
    {
        return true;
    }

    if request
        .take_profit
        .zip(active_plan.planned_take_profit)
        .is_some_and(|(requested, planned)| requested != planned)
    {
        return true;
    }

    request
        .setup_tag
        .as_ref()
        .zip(active_plan.setup_tag.as_ref())
        .is_some_and(|(requested, planned)| !requested.eq_ignore_ascii_case(planned))
}

fn same_intervention_signature(left: &CoachingIntervention, right: &CoachingIntervention) -> bool {
    left.user_id == right.user_id
        && left.symbol == right.symbol
        && canonical_reason_codes(&left.challenge_reasons)
            == canonical_reason_codes(&right.challenge_reasons)
}

fn canonical_reason_codes(reasons: &[ChallengeReason]) -> Vec<&'static str> {
    let mut codes = reasons
        .iter()
        .map(challenge_reason_code)
        .collect::<Vec<_>>();
    codes.sort_unstable();
    codes.dedup();
    codes
}

fn challenge_reason_code(reason: &ChallengeReason) -> &'static str {
    match reason {
        ChallengeReason::MissingStopLoss => "missing_stop_loss",
        ChallengeReason::StopLossTooWide => "stop_loss_too_wide",
        ChallengeReason::TakeProfitTooTight => "take_profit_too_tight",
        ChallengeReason::RepeatingHighLossPattern => "repeating_high_loss_pattern",
        ChallengeReason::ShadowBeatsActual => "shadow_beats_actual",
        ChallengeReason::ConsecutiveRiskOverrides => "consecutive_risk_overrides",
        ChallengeReason::ConflictsWithActivePlan => "conflicts_with_active_plan",
    }
}

fn within_intervention_cooldown(existing_generated_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    now.signed_duration_since(existing_generated_at)
        < Duration::minutes(INTERVENTION_REPEAT_COOLDOWN_MINUTES)
}

fn episode_key(user_id: &str, symbol: &str) -> String {
    format!("{}::{}", user_id, symbol)
}

fn deviation_label(kind: &PlanDeviationKind) -> &'static str {
    match kind {
        PlanDeviationKind::MissingStopLoss => "MISSING_STOP_LOSS",
        PlanDeviationKind::TakeProfitTooEarly => "TAKE_PROFIT_TOO_EARLY",
        PlanDeviationKind::RevengeTrade => "REVENGE_TRADE",
        PlanDeviationKind::ChasingHigh => "CHASING_HIGH",
        PlanDeviationKind::OverrideRisk => "OVERRIDE_RISK",
    }
}

fn pct_distance(side: PositionSide, entry: Decimal, target: Decimal) -> Option<Decimal> {
    if entry.is_zero() {
        return None;
    }

    let numerator = match side {
        PositionSide::Long => target - entry,
        PositionSide::Short => entry - target,
    };

    Some((numerator / entry * Decimal::from(100u32)).abs())
}

fn average(values: Vec<Decimal>) -> Option<Decimal> {
    if values.is_empty() {
        return None;
    }

    let len = u64::try_from(values.len()).ok()?;
    let total = values
        .into_iter()
        .fold(Decimal::ZERO, |acc, value| acc + value);
    Some(total / Decimal::from(len))
}

fn top_setup_stats(aggregate: HashMap<String, (u32, u32)>) -> Vec<SetupStat> {
    let mut rows = aggregate
        .into_iter()
        .map(|(setup_tag, (appearances, wins))| SetupStat {
            setup_tag,
            appearances,
            win_rate_pct: if appearances == 0 {
                Decimal::ZERO
            } else {
                Decimal::from(wins) / Decimal::from(appearances) * Decimal::from(100u32)
            },
        })
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| right.win_rate_pct.cmp(&left.win_rate_pct));
    rows.truncate(3);
    rows
}

fn top_pattern_stats(aggregate: HashMap<String, u32>) -> Vec<PatternStat> {
    let mut rows = aggregate
        .into_iter()
        .map(|(pattern, count)| PatternStat { pattern, count })
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| right.count.cmp(&left.count));
    rows.truncate(5);
    rows
}

fn derive_emotional_weaknesses(patterns: &[PatternStat]) -> Vec<String> {
    patterns
        .iter()
        .filter(|pattern| pattern.count >= 1)
        .map(|pattern| match pattern.pattern.as_str() {
            "MISSING_STOP_LOSS" => "你在关键动作里仍有不设止损的倾向".to_owned(),
            "CHASING_HIGH" => "你在强势行情里容易追涨".to_owned(),
            "TAKE_PROFIT_TOO_EARLY" => "你经常过早止盈，吃不满趋势".to_owned(),
            "OVERRIDE_RISK" => "你有覆盖系统风控的习惯".to_owned(),
            _ => format!("你在 {} 上需要更多纪律约束", pattern.pattern),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentor_core::{InstrumentType, PositionSide};
    use mentor_trade::TradePlanStatus;

    fn dec(value: i64) -> Decimal {
        Decimal::new(value, 0)
    }

    #[test]
    fn ingesting_trade_events_builds_profile_and_risky_patterns() {
        let engine = CoachEngine::default();
        let user = UserId("alice".into());

        let plan = TradePlan {
            plan_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "NVDA".into(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            planned_entry_price: dec(100),
            planned_stop_loss: Some(dec(95)),
            planned_take_profit: Some(dec(115)),
            setup_tag: Some("MA20_PULLBACK".into()),
            status: TradePlanStatus::Draft,
            created_at: utc_now(),
        };

        let lot = HoldingLot {
            holding_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "NVDA".into(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            quantity: dec(10),
            entry_price: dec(100),
            stop_loss: Some(dec(95)),
            take_profit: Some(dec(115)),
            setup_tag: Some("MA20_PULLBACK".into()),
            committed_at: utc_now(),
        };

        let deviation = PlanDeviation {
            deviation_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "NVDA".into(),
            setup_tag: Some("MA20_PULLBACK".into()),
            kind: PlanDeviationKind::ChasingHigh,
            expected: "wait for MA20 pullback".into(),
            actual: "bought into extension".into(),
            severity: 8,
            detected_at: utc_now(),
        };

        let shadow = ShadowOutcome {
            shadow_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "NVDA".into(),
            setup_tag: Some("MA20_PULLBACK".into()),
            actual_pnl_pct: Some(Decimal::new(-8, 0)),
            shadow_pnl_pct: Some(Decimal::new(6, 0)),
            closed_at: utc_now(),
        };

        engine
            .ingest_event(user.clone(), BehaviorEvent::TradePlanCreated { plan })
            .unwrap();
        engine
            .ingest_event(user.clone(), BehaviorEvent::HoldingCommitted { lot })
            .unwrap();
        let profile = engine
            .ingest_event(
                user.clone(),
                BehaviorEvent::PlanDeviationDetected { deviation },
            )
            .unwrap();
        assert_eq!(
            profile.typical_stop_loss_pct.unwrap().round_dp(2),
            Decimal::new(5, 0)
        );
        engine
            .ingest_event(
                user.clone(),
                BehaviorEvent::ShadowOrderClosed { outcome: shadow },
            )
            .unwrap();
        let profile = engine.get_discipline_profile(&user).unwrap();

        assert_eq!(profile.preferred_setups[0].setup_tag, "MA20_PULLBACK");
        assert!(
            profile
                .risky_patterns
                .iter()
                .any(|pattern| pattern.pattern == "CHASING_HIGH")
        );
        assert!(!profile.profile_timeline.is_empty());
    }

    #[test]
    fn similarity_uses_setup_and_missing_stop_loss() {
        let engine = CoachEngine::default();
        let user = UserId("bob".into());

        let lot = HoldingLot {
            holding_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "TSLA".into(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            quantity: dec(5),
            entry_price: dec(200),
            stop_loss: None,
            take_profit: Some(dec(240)),
            setup_tag: Some("MACD_GOLDEN_CROSS".into()),
            committed_at: utc_now(),
        };

        let shadow = ShadowOutcome {
            shadow_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "TSLA".into(),
            setup_tag: Some("MACD_GOLDEN_CROSS".into()),
            actual_pnl_pct: Some(Decimal::new(-9, 0)),
            shadow_pnl_pct: Some(Decimal::new(4, 0)),
            closed_at: utc_now(),
        };

        engine
            .ingest_event(user.clone(), BehaviorEvent::HoldingCommitted { lot })
            .unwrap();
        engine
            .ingest_event(
                user.clone(),
                BehaviorEvent::ShadowOrderClosed { outcome: shadow },
            )
            .unwrap();

        let request = CurrentActionEvaluationRequest {
            user_id: user,
            symbol: "TSLA".into(),
            intended_side: PositionSide::Long,
            requested_action: "open_position".into(),
            entry_price: Some(dec(210)),
            stop_loss: None,
            take_profit: Some(dec(250)),
            setup_tag: Some("MACD_GOLDEN_CROSS".into()),
            notes: Some("准备追一下".into()),
            trade_context: None,
            override_count: 0,
        };

        let cases = engine.find_similarity_cases(&request).unwrap();
        assert!(!cases.is_empty());
        assert!(cases[0].similarity_score > 0.5);
    }

    #[test]
    fn missing_stop_loss_and_loss_history_trigger_challenge() {
        let engine = CoachEngine::default();
        let user = UserId("carol".into());

        let lot = HoldingLot {
            holding_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "AAPL".into(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            quantity: dec(3),
            entry_price: dec(100),
            stop_loss: None,
            take_profit: Some(dec(105)),
            setup_tag: Some("BREAKOUT".into()),
            committed_at: utc_now(),
        };

        let deviation = PlanDeviation {
            deviation_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "AAPL".into(),
            setup_tag: Some("BREAKOUT".into()),
            kind: PlanDeviationKind::ChasingHigh,
            expected: "wait for clean breakout".into(),
            actual: "chased extension".into(),
            severity: 9,
            detected_at: utc_now(),
        };

        let shadow = ShadowOutcome {
            shadow_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "AAPL".into(),
            setup_tag: Some("BREAKOUT".into()),
            actual_pnl_pct: Some(Decimal::new(-7, 0)),
            shadow_pnl_pct: Some(Decimal::new(3, 0)),
            closed_at: utc_now(),
        };

        engine
            .ingest_event(user.clone(), BehaviorEvent::HoldingCommitted { lot })
            .unwrap();
        engine
            .ingest_event(
                user.clone(),
                BehaviorEvent::PlanDeviationDetected { deviation },
            )
            .unwrap();
        engine
            .ingest_event(
                user.clone(),
                BehaviorEvent::ShadowOrderClosed { outcome: shadow },
            )
            .unwrap();

        let request = CurrentActionEvaluationRequest {
            user_id: user,
            symbol: "AAPL".into(),
            intended_side: PositionSide::Long,
            requested_action: "open_position".into(),
            entry_price: Some(dec(110)),
            stop_loss: None,
            take_profit: Some(dec(114)),
            setup_tag: Some("BREAKOUT".into()),
            notes: Some("又想追一下".into()),
            trade_context: None,
            override_count: 2,
        };

        let evaluation = engine.evaluate_current_action(&request).unwrap();
        let intervention = evaluation.intervention.expect("expected intervention");

        assert!(matches!(intervention.level, InterventionLevel::Challenge));
        assert!(
            intervention
                .challenge_reasons
                .contains(&ChallengeReason::MissingStopLoss)
        );
        assert!(intervention.requires_confirmation);
    }

    #[test]
    fn history_and_status_updates_are_queryable() {
        let engine = CoachEngine::default();
        let user = UserId("dora".into());

        let request = CurrentActionEvaluationRequest {
            user_id: user.clone(),
            symbol: "AMD".into(),
            intended_side: PositionSide::Long,
            requested_action: "open_position".into(),
            entry_price: Some(dec(100)),
            stop_loss: None,
            take_profit: Some(dec(105)),
            setup_tag: Some("BREAKOUT".into()),
            notes: Some("直接冲".into()),
            trade_context: None,
            override_count: 2,
        };

        engine
            .ingest_event(
                user.clone(),
                BehaviorEvent::InteractionCaptured {
                    thread_id: Some("thread-1".into()),
                    message: "我准备买 AMD".into(),
                    detected_intent: Some("create_position".into()),
                    symbol: Some("AMD".into()),
                    setup_tag: Some("BREAKOUT".into()),
                },
            )
            .unwrap();

        let intervention = engine
            .build_coaching_intervention(&request)
            .unwrap()
            .expect("intervention should exist");

        let history = engine.get_history(&user).unwrap();
        assert_eq!(history.events.len(), 1);
        assert_eq!(history.interventions.len(), 1);

        let updated = engine
            .update_intervention_status(
                &user,
                intervention.intervention_id,
                CoachingInterventionStatus::Acknowledged,
            )
            .unwrap();
        assert!(matches!(
            updated.status,
            CoachingInterventionStatus::Acknowledged
        ));
    }

    #[test]
    fn repeated_same_risk_reuses_existing_intervention() {
        let engine = CoachEngine::default();
        let user = UserId("iris".into());

        let request = CurrentActionEvaluationRequest {
            user_id: user.clone(),
            symbol: "AMD".into(),
            intended_side: PositionSide::Long,
            requested_action: "open_position".into(),
            entry_price: Some(dec(100)),
            stop_loss: None,
            take_profit: Some(dec(105)),
            setup_tag: Some("BREAKOUT".into()),
            notes: Some("直接冲".into()),
            trade_context: None,
            override_count: 2,
        };

        let first = engine.evaluate_current_action(&request).unwrap();
        let second = engine.evaluate_current_action(&request).unwrap();

        let first_intervention = first.intervention.expect("first intervention");
        let second_intervention = second.intervention.expect("second intervention");
        assert_eq!(
            first_intervention.intervention_id,
            second_intervention.intervention_id
        );
        assert!(matches!(
            second_intervention.status,
            CoachingInterventionStatus::Shown
        ));

        let history = engine.get_history(&user).unwrap();
        assert_eq!(history.interventions.len(), 1);
    }

    #[test]
    fn acknowledged_intervention_enters_cooldown_for_same_signature() {
        let engine = CoachEngine::default();
        let user = UserId("jane".into());

        let request = CurrentActionEvaluationRequest {
            user_id: user.clone(),
            symbol: "TSLA".into(),
            intended_side: PositionSide::Long,
            requested_action: "open_position".into(),
            entry_price: Some(dec(220)),
            stop_loss: None,
            take_profit: Some(dec(230)),
            setup_tag: Some("BREAKOUT".into()),
            notes: Some("继续追".into()),
            trade_context: None,
            override_count: 2,
        };

        let first = engine.evaluate_current_action(&request).unwrap();
        let first_intervention = first.intervention.expect("first intervention");
        engine
            .update_intervention_status(
                &user,
                first_intervention.intervention_id,
                CoachingInterventionStatus::Acknowledged,
            )
            .unwrap();

        let second = engine.evaluate_current_action(&request).unwrap();
        assert!(second.intervention.is_none());

        let history = engine.get_history(&user).unwrap();
        assert_eq!(history.interventions.len(), 1);
        assert!(matches!(
            history.interventions[0].status,
            CoachingInterventionStatus::Acknowledged
        ));
    }

    #[test]
    fn trade_context_plan_stop_loss_suppresses_missing_stop_reason() {
        let engine = CoachEngine::default();
        let user = UserId("ella".into());

        let request = CurrentActionEvaluationRequest {
            user_id: user.clone(),
            symbol: "NVDA".into(),
            intended_side: PositionSide::Long,
            requested_action: "open_position".into(),
            entry_price: Some(dec(600)),
            stop_loss: None,
            take_profit: None,
            setup_tag: None,
            notes: Some("准备按计划开仓".into()),
            trade_context: Some(TradeContextSnapshot {
                user_id: user,
                symbol: "NVDA".into(),
                active_plan: Some(TradePlan {
                    plan_id: Uuid::new_v4(),
                    user_id: UserId("ella".into()),
                    symbol: "NVDA".into(),
                    instrument_type: InstrumentType::Stock,
                    side: PositionSide::Long,
                    planned_entry_price: dec(600),
                    planned_stop_loss: Some(dec(580)),
                    planned_take_profit: Some(dec(645)),
                    setup_tag: Some("BREAKOUT".into()),
                    status: TradePlanStatus::Active,
                    created_at: utc_now(),
                }),
                open_drafts: Vec::new(),
                holdings: Vec::new(),
                recent_deviations: vec![
                    PlanDeviation {
                        deviation_id: Uuid::new_v4(),
                        user_id: UserId("ella".into()),
                        symbol: "NVDA".into(),
                        setup_tag: Some("BREAKOUT".into()),
                        kind: PlanDeviationKind::OverrideRisk,
                        expected: "respect risk".into(),
                        actual: "override 1".into(),
                        severity: 30,
                        detected_at: utc_now(),
                    },
                    PlanDeviation {
                        deviation_id: Uuid::new_v4(),
                        user_id: UserId("ella".into()),
                        symbol: "NVDA".into(),
                        setup_tag: Some("BREAKOUT".into()),
                        kind: PlanDeviationKind::OverrideRisk,
                        expected: "respect risk".into(),
                        actual: "override 2".into(),
                        severity: 32,
                        detected_at: utc_now(),
                    },
                ],
                recent_shadow_outcomes: Vec::new(),
                override_risk_streak: 2,
            }),
            override_count: 0,
        };

        let evaluation = engine.evaluate_current_action(&request).unwrap();
        let intervention = evaluation.intervention.expect("expected intervention");
        assert!(
            intervention
                .challenge_reasons
                .contains(&ChallengeReason::ConsecutiveRiskOverrides)
        );
        assert!(
            !intervention
                .challenge_reasons
                .contains(&ChallengeReason::MissingStopLoss)
        );
    }

    #[test]
    fn trade_context_plan_conflict_and_shadow_delta_trigger_stronger_coaching() {
        let engine = CoachEngine::default();
        let user = UserId("frank".into());

        let request = CurrentActionEvaluationRequest {
            user_id: user.clone(),
            symbol: "TSLA".into(),
            intended_side: PositionSide::Long,
            requested_action: "open_position".into(),
            entry_price: Some(dec(220)),
            stop_loss: Some(dec(190)),
            take_profit: Some(dec(228)),
            setup_tag: Some("CHASE".into()),
            notes: Some("想直接追".into()),
            trade_context: Some(TradeContextSnapshot {
                user_id: user,
                symbol: "TSLA".into(),
                active_plan: Some(TradePlan {
                    plan_id: Uuid::new_v4(),
                    user_id: UserId("frank".into()),
                    symbol: "TSLA".into(),
                    instrument_type: InstrumentType::Stock,
                    side: PositionSide::Long,
                    planned_entry_price: dec(210),
                    planned_stop_loss: Some(dec(205)),
                    planned_take_profit: Some(dec(240)),
                    setup_tag: Some("PULLBACK".into()),
                    status: TradePlanStatus::Active,
                    created_at: utc_now(),
                }),
                open_drafts: Vec::new(),
                holdings: Vec::new(),
                recent_deviations: vec![PlanDeviation {
                    deviation_id: Uuid::new_v4(),
                    user_id: UserId("frank".into()),
                    symbol: "TSLA".into(),
                    setup_tag: Some("PULLBACK".into()),
                    kind: PlanDeviationKind::ChasingHigh,
                    expected: "wait for pullback".into(),
                    actual: "bought extension".into(),
                    severity: 50,
                    detected_at: utc_now(),
                }],
                recent_shadow_outcomes: vec![ShadowOutcome {
                    shadow_id: Uuid::new_v4(),
                    user_id: UserId("frank".into()),
                    symbol: "TSLA".into(),
                    setup_tag: Some("PULLBACK".into()),
                    actual_pnl_pct: Some(dec(-8)),
                    shadow_pnl_pct: Some(dec(3)),
                    closed_at: utc_now(),
                }],
                override_risk_streak: 0,
            }),
            override_count: 0,
        };

        let evaluation = engine.evaluate_current_action(&request).unwrap();
        let intervention = evaluation.intervention.expect("expected intervention");
        assert!(
            intervention
                .challenge_reasons
                .contains(&ChallengeReason::ConflictsWithActivePlan)
        );
        assert!(
            intervention
                .challenge_reasons
                .contains(&ChallengeReason::ShadowBeatsActual)
        );
    }

    #[test]
    fn snapshot_round_trip_preserves_state() {
        let engine = CoachEngine::default();
        let user = UserId("snapshot".into());
        let lot = HoldingLot {
            holding_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "NVDA".into(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            quantity: dec(10),
            entry_price: dec(100),
            stop_loss: Some(dec(95)),
            take_profit: Some(dec(110)),
            setup_tag: Some("MA20_PULLBACK".into()),
            committed_at: utc_now(),
        };

        let shadow = ShadowOutcome {
            shadow_id: Uuid::new_v4(),
            user_id: user.clone(),
            symbol: "NVDA".into(),
            setup_tag: Some("MA20_PULLBACK".into()),
            actual_pnl_pct: Some(Decimal::new(-5, 0)),
            shadow_pnl_pct: Some(Decimal::new(3, 0)),
            closed_at: utc_now(),
        };

        engine
            .ingest_event(user.clone(), BehaviorEvent::HoldingCommitted { lot })
            .unwrap();
        engine
            .ingest_event(
                user.clone(),
                BehaviorEvent::ShadowOrderClosed { outcome: shadow },
            )
            .unwrap();

        let profile_before = engine.get_discipline_profile(&user).unwrap();
        assert!(!profile_before.profile_timeline.is_empty());
        let history_before = engine.get_history(&user).unwrap();

        let snapshot = engine.take_snapshot().unwrap();
        let restored = CoachEngine::default();
        assert!(matches!(
            restored.get_discipline_profile(&user),
            Err(MentorError::NotFound(_))
        ));

        restored.restore_snapshot(snapshot).unwrap();

        let profile_after = restored.get_discipline_profile(&user).unwrap();
        let history_after = restored.get_history(&user).unwrap();

        assert_eq!(
            profile_before.profile_timeline.len(),
            profile_after.profile_timeline.len()
        );
        assert_eq!(history_before.events.len(), history_after.events.len());
        assert_eq!(history_after.completed_episodes.len(), 1);
    }
}
