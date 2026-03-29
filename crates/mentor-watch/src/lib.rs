use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use mentor_core::{InstrumentType, MentorError, MentorResult, UserId, utc_now};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchSnapshot {
    pub watches_by_user: HashMap<String, Vec<WatchTarget>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchIntent {
    pub thesis: String,
    pub setup_tag: Option<String>,
    pub trigger_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TriggerCondition {
    PriceTouchesMa20,
    MacdGoldenCross,
    ThesisInvalidated,
    CustomRule { description: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerPolicy {
    pub condition: TriggerCondition,
    pub notify_cooldown_minutes: u32,
    pub require_confirmation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertRule {
    pub alert_id: Uuid,
    pub symbol: String,
    pub policy: TriggerPolicy,
    pub created_at: DateTime<Utc>,
    pub last_triggered_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchReviewState {
    Fresh,
    Monitoring,
    Triggered,
    Archived,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchTarget {
    pub watch_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub note: Option<String>,
    pub intent: WatchIntent,
    pub alerts: Vec<AlertRule>,
    pub review_state: WatchReviewState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateWatchTarget {
    pub user_id: UserId,
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub note: Option<String>,
    pub intent: WatchIntent,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateWatchTarget {
    pub note: Option<String>,
    pub intent: Option<WatchIntent>,
    pub review_state: Option<WatchReviewState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAlertRule {
    pub condition: TriggerCondition,
    pub notify_cooldown_minutes: u32,
    pub require_confirmation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerEvaluationInput {
    pub user_id: UserId,
    pub symbol: String,
    pub occurred_at: DateTime<Utc>,
    pub price_touches_ma20: bool,
    pub macd_golden_cross: bool,
    pub thesis_invalidated: bool,
    pub custom_rule_matches: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MarketTriggerContext {
    pub current_price: Option<Decimal>,
    pub ma20_price: Option<Decimal>,
    pub quote_stale: bool,
    pub latest_signal_summaries: Vec<String>,
    pub thesis_invalidated: bool,
    pub custom_rule_matches: Vec<String>,
    pub ma_touch_tolerance_bps: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerHit {
    pub watch_id: Uuid,
    pub alert_id: Uuid,
    pub symbol: String,
    pub reason: String,
    pub require_confirmation: bool,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Default)]
struct WatchRepository {
    watches_by_user: HashMap<String, HashMap<Uuid, WatchTarget>>,
}

#[derive(Debug, Clone)]
pub struct WatchService {
    repo: Arc<RwLock<WatchRepository>>,
}

impl Default for WatchService {
    fn default() -> Self {
        Self {
            repo: Arc::new(RwLock::new(WatchRepository::default())),
        }
    }
}

impl WatchService {
    pub fn create_watch_target(&self, input: CreateWatchTarget) -> MentorResult<WatchTarget> {
        let symbol = normalized_symbol(&input.symbol)?;
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;

        let user_bucket = repo
            .watches_by_user
            .entry(input.user_id.0.clone())
            .or_default();
        if user_bucket.values().any(|target| target.symbol == symbol) {
            return Err(MentorError::Conflict(format!(
                "watch target already exists for symbol={symbol}"
            )));
        }

        let watch = WatchTarget {
            watch_id: Uuid::new_v4(),
            user_id: input.user_id,
            symbol,
            instrument_type: input.instrument_type,
            note: input.note,
            intent: input.intent,
            alerts: Vec::new(),
            review_state: WatchReviewState::Fresh,
        };
        user_bucket.insert(watch.watch_id, watch.clone());
        Ok(watch)
    }

    pub fn list_watch_targets(&self, user_id: &UserId) -> MentorResult<Vec<WatchTarget>> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;
        let mut rows = repo
            .watches_by_user
            .get(&user_id.0)
            .map(|bucket| bucket.values().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        rows.sort_by(|left, right| left.symbol.cmp(&right.symbol));
        Ok(rows)
    }

    pub fn get_watch_target(&self, user_id: &UserId, watch_id: Uuid) -> MentorResult<WatchTarget> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;
        let target = repo
            .watches_by_user
            .get(&user_id.0)
            .and_then(|bucket| bucket.get(&watch_id))
            .cloned()
            .ok_or_else(|| MentorError::NotFound(format!("watch target not found: {watch_id}")))?;
        Ok(target)
    }

    pub fn update_watch_target(
        &self,
        user_id: &UserId,
        watch_id: Uuid,
        input: UpdateWatchTarget,
    ) -> MentorResult<WatchTarget> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;
        let target = repo
            .watches_by_user
            .get_mut(&user_id.0)
            .and_then(|bucket| bucket.get_mut(&watch_id))
            .ok_or_else(|| MentorError::NotFound(format!("watch target not found: {watch_id}")))?;

        if let Some(note) = input.note {
            target.note = Some(note);
        }
        if let Some(intent) = input.intent {
            target.intent = intent;
        }
        if let Some(state) = input.review_state {
            target.review_state = state;
        }
        Ok(target.clone())
    }

    pub fn delete_watch_target(&self, user_id: &UserId, watch_id: Uuid) -> MentorResult<bool> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;
        let removed = repo
            .watches_by_user
            .get_mut(&user_id.0)
            .map(|bucket| bucket.remove(&watch_id).is_some())
            .unwrap_or(false);
        Ok(removed)
    }

    pub fn add_alert_rule(
        &self,
        user_id: &UserId,
        watch_id: Uuid,
        input: CreateAlertRule,
    ) -> MentorResult<AlertRule> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;
        let target = repo
            .watches_by_user
            .get_mut(&user_id.0)
            .and_then(|bucket| bucket.get_mut(&watch_id))
            .ok_or_else(|| MentorError::NotFound(format!("watch target not found: {watch_id}")))?;

        let rule = AlertRule {
            alert_id: Uuid::new_v4(),
            symbol: target.symbol.clone(),
            policy: TriggerPolicy {
                condition: input.condition,
                notify_cooldown_minutes: input.notify_cooldown_minutes,
                require_confirmation: input.require_confirmation,
            },
            created_at: utc_now(),
            last_triggered_at: None,
        };
        target.alerts.push(rule.clone());
        Ok(rule)
    }

    pub fn remove_alert_rule(
        &self,
        user_id: &UserId,
        watch_id: Uuid,
        alert_id: Uuid,
    ) -> MentorResult<bool> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;
        let target = repo
            .watches_by_user
            .get_mut(&user_id.0)
            .and_then(|bucket| bucket.get_mut(&watch_id))
            .ok_or_else(|| MentorError::NotFound(format!("watch target not found: {watch_id}")))?;

        let before = target.alerts.len();
        target.alerts.retain(|rule| rule.alert_id != alert_id);
        Ok(before != target.alerts.len())
    }

    pub fn evaluate_triggers(
        &self,
        input: TriggerEvaluationInput,
    ) -> MentorResult<Vec<TriggerHit>> {
        let symbol = normalized_symbol(&input.symbol)?;
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;
        let mut hits = Vec::new();

        let Some(bucket) = repo.watches_by_user.get_mut(&input.user_id.0) else {
            return Ok(hits);
        };

        for target in bucket.values_mut() {
            if target.symbol != symbol {
                continue;
            }

            let mut target_triggered = false;
            for rule in &mut target.alerts {
                if !condition_matches(&rule.policy.condition, &input) {
                    continue;
                }
                if !cooldown_passed(
                    rule.last_triggered_at,
                    &input.occurred_at,
                    rule.policy.notify_cooldown_minutes,
                ) {
                    continue;
                }

                rule.last_triggered_at = Some(input.occurred_at);
                target_triggered = true;
                hits.push(TriggerHit {
                    watch_id: target.watch_id,
                    alert_id: rule.alert_id,
                    symbol: target.symbol.clone(),
                    reason: condition_reason(&rule.policy.condition),
                    require_confirmation: rule.policy.require_confirmation,
                    occurred_at: input.occurred_at,
                });
            }

            if target_triggered {
                target.review_state = WatchReviewState::Triggered;
            } else if matches!(target.review_state, WatchReviewState::Fresh) {
                target.review_state = WatchReviewState::Monitoring;
            }
        }

        Ok(hits)
    }

    pub fn evaluate_market_context(
        &self,
        user_id: UserId,
        symbol: impl Into<String>,
        occurred_at: DateTime<Utc>,
        context: MarketTriggerContext,
    ) -> MentorResult<Vec<TriggerHit>> {
        let input =
            TriggerEvaluationInput::from_market_context(user_id, symbol, occurred_at, context)?;
        self.evaluate_triggers(input)
    }

    pub fn export_snapshot(&self) -> MentorResult<WatchSnapshot> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;

        let mut watches_by_user = HashMap::new();
        for (user, bucket) in &repo.watches_by_user {
            let mut targets = bucket.values().cloned().collect::<Vec<_>>();
            targets.sort_by(|left, right| left.watch_id.cmp(&right.watch_id));
            watches_by_user.insert(user.clone(), targets);
        }

        Ok(WatchSnapshot { watches_by_user })
    }

    pub fn import_snapshot(&self, snapshot: WatchSnapshot) -> MentorResult<()> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("watch repository lock poisoned".into()))?;

        repo.watches_by_user.clear();
        for (user, targets) in snapshot.watches_by_user {
            let mut bucket = HashMap::new();
            for target in targets {
                bucket.insert(target.watch_id, target);
            }
            repo.watches_by_user.insert(user, bucket);
        }

        Ok(())
    }
}

fn normalized_symbol(value: &str) -> MentorResult<String> {
    let symbol = value.trim().to_uppercase();
    if symbol.is_empty() {
        return Err(MentorError::InvalidInput("symbol must not be empty".into()));
    }
    Ok(symbol)
}

impl TriggerEvaluationInput {
    pub fn from_market_context(
        user_id: UserId,
        symbol: impl Into<String>,
        occurred_at: DateTime<Utc>,
        context: MarketTriggerContext,
    ) -> MentorResult<Self> {
        Ok(Self {
            user_id,
            symbol: normalized_symbol(&symbol.into())?,
            occurred_at,
            price_touches_ma20: price_touches_ma20(&context),
            macd_golden_cross: signal_contains_macd_golden_cross(&context.latest_signal_summaries),
            thesis_invalidated: context.thesis_invalidated
                || signal_contains_thesis_invalidation(&context.latest_signal_summaries),
            custom_rule_matches: context.custom_rule_matches,
        })
    }
}

fn cooldown_passed(
    last_triggered_at: Option<DateTime<Utc>>,
    occurred_at: &DateTime<Utc>,
    cooldown_minutes: u32,
) -> bool {
    let Some(last) = last_triggered_at else {
        return true;
    };
    if cooldown_minutes == 0 {
        return true;
    }

    let elapsed = occurred_at.signed_duration_since(last).num_minutes();
    elapsed >= i64::from(cooldown_minutes)
}

fn price_touches_ma20(context: &MarketTriggerContext) -> bool {
    if context.quote_stale {
        return false;
    }

    let Some(current_price) = context.current_price else {
        return false;
    };
    let Some(ma20_price) = context.ma20_price else {
        return false;
    };
    if current_price <= Decimal::ZERO || ma20_price <= Decimal::ZERO {
        return false;
    }

    let tolerance_bps = i64::from(context.ma_touch_tolerance_bps.unwrap_or(100));
    let tolerance = ma20_price.abs() * Decimal::from(tolerance_bps) / Decimal::from(10_000_i64);
    (current_price - ma20_price).abs() <= tolerance
}

fn signal_contains_macd_golden_cross(summaries: &[String]) -> bool {
    summaries.iter().any(|summary| {
        let normalized = summary.to_lowercase();
        normalized.contains("golden cross") || summary.contains("金叉")
    })
}

fn signal_contains_thesis_invalidation(summaries: &[String]) -> bool {
    summaries.iter().any(|summary| {
        let normalized = summary.to_lowercase();
        normalized.contains("thesis invalidated")
            || normalized.contains("invalidated")
            || summary.contains("失效")
    })
}

fn condition_matches(condition: &TriggerCondition, input: &TriggerEvaluationInput) -> bool {
    match condition {
        TriggerCondition::PriceTouchesMa20 => input.price_touches_ma20,
        TriggerCondition::MacdGoldenCross => input.macd_golden_cross,
        TriggerCondition::ThesisInvalidated => input.thesis_invalidated,
        TriggerCondition::CustomRule { description } => input
            .custom_rule_matches
            .iter()
            .any(|match_name| match_name == description),
    }
}

fn condition_reason(condition: &TriggerCondition) -> String {
    match condition {
        TriggerCondition::PriceTouchesMa20 => "price_touches_ma20".into(),
        TriggerCondition::MacdGoldenCross => "macd_golden_cross".into(),
        TriggerCondition::ThesisInvalidated => "thesis_invalidated".into(),
        TriggerCondition::CustomRule { description } => {
            format!("custom_rule:{description}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use rust_decimal_macros::dec;
    use serde_json;

    fn user() -> UserId {
        UserId("watch-user".into())
    }

    fn watch_intent() -> WatchIntent {
        WatchIntent {
            thesis: "NVDA trend continuation".into(),
            setup_tag: Some("MA20_PULLBACK".into()),
            trigger_hint: Some("touch ma20".into()),
        }
    }

    #[test]
    fn watch_target_crud_flow_works() {
        let service = WatchService::default();
        let created = service
            .create_watch_target(CreateWatchTarget {
                user_id: user(),
                symbol: "nvda".into(),
                instrument_type: InstrumentType::Stock,
                note: Some("priority".into()),
                intent: watch_intent(),
            })
            .unwrap();

        let listed = service.list_watch_targets(&user()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].symbol, "NVDA");

        let fetched = service.get_watch_target(&user(), created.watch_id).unwrap();
        assert_eq!(fetched.intent.setup_tag.as_deref(), Some("MA20_PULLBACK"));

        let updated = service
            .update_watch_target(
                &user(),
                created.watch_id,
                UpdateWatchTarget {
                    note: Some("updated note".into()),
                    intent: None,
                    review_state: Some(WatchReviewState::Monitoring),
                },
            )
            .unwrap();
        assert_eq!(updated.note.as_deref(), Some("updated note"));
        assert!(matches!(updated.review_state, WatchReviewState::Monitoring));

        let removed = service
            .delete_watch_target(&user(), created.watch_id)
            .unwrap();
        assert!(removed);
        assert!(service.list_watch_targets(&user()).unwrap().is_empty());
    }

    #[test]
    fn alert_rule_crud_and_trigger_evaluation_with_cooldown() {
        let service = WatchService::default();
        let created = service
            .create_watch_target(CreateWatchTarget {
                user_id: user(),
                symbol: "TSLA".into(),
                instrument_type: InstrumentType::Stock,
                note: None,
                intent: watch_intent(),
            })
            .unwrap();

        let alert = service
            .add_alert_rule(
                &user(),
                created.watch_id,
                CreateAlertRule {
                    condition: TriggerCondition::PriceTouchesMa20,
                    notify_cooldown_minutes: 30,
                    require_confirmation: true,
                },
            )
            .unwrap();

        let now = utc_now();
        let first_hits = service
            .evaluate_triggers(TriggerEvaluationInput {
                user_id: user(),
                symbol: "tsla".into(),
                occurred_at: now,
                price_touches_ma20: true,
                macd_golden_cross: false,
                thesis_invalidated: false,
                custom_rule_matches: vec![],
            })
            .unwrap();
        assert_eq!(first_hits.len(), 1);
        assert!(first_hits[0].require_confirmation);

        let second_hits = service
            .evaluate_triggers(TriggerEvaluationInput {
                user_id: user(),
                symbol: "TSLA".into(),
                occurred_at: now + Duration::minutes(10),
                price_touches_ma20: true,
                macd_golden_cross: false,
                thesis_invalidated: false,
                custom_rule_matches: vec![],
            })
            .unwrap();
        assert!(second_hits.is_empty());

        let third_hits = service
            .evaluate_triggers(TriggerEvaluationInput {
                user_id: user(),
                symbol: "TSLA".into(),
                occurred_at: now + Duration::minutes(35),
                price_touches_ma20: true,
                macd_golden_cross: false,
                thesis_invalidated: false,
                custom_rule_matches: vec![],
            })
            .unwrap();
        assert_eq!(third_hits.len(), 1);
        assert_eq!(third_hits[0].alert_id, alert.alert_id);

        let removed = service
            .remove_alert_rule(&user(), created.watch_id, alert.alert_id)
            .unwrap();
        assert!(removed);
    }

    #[test]
    fn market_context_derives_ma20_and_macd_flags() {
        let input = TriggerEvaluationInput::from_market_context(
            user(),
            "nvda",
            utc_now(),
            MarketTriggerContext {
                current_price: Some(dec!(100.4)),
                ma20_price: Some(dec!(100)),
                quote_stale: false,
                latest_signal_summaries: vec!["MACD golden cross on daily".into()],
                thesis_invalidated: false,
                custom_rule_matches: vec!["breakout_ready".into()],
                ma_touch_tolerance_bps: Some(100),
            },
        )
        .unwrap();

        assert!(input.price_touches_ma20);
        assert!(input.macd_golden_cross);
        assert_eq!(input.custom_rule_matches, vec!["breakout_ready"]);
    }

    #[test]
    fn stale_quote_does_not_trigger_ma20_touch() {
        let input = TriggerEvaluationInput::from_market_context(
            user(),
            "tsla",
            utc_now(),
            MarketTriggerContext {
                current_price: Some(dec!(100.1)),
                ma20_price: Some(dec!(100)),
                quote_stale: true,
                latest_signal_summaries: Vec::new(),
                thesis_invalidated: false,
                custom_rule_matches: Vec::new(),
                ma_touch_tolerance_bps: Some(100),
            },
        )
        .unwrap();

        assert!(!input.price_touches_ma20);
    }

    #[test]
    fn custom_rule_and_macd_trigger_match_independently() {
        let service = WatchService::default();
        let created = service
            .create_watch_target(CreateWatchTarget {
                user_id: user(),
                symbol: "BTCUSDT".into(),
                instrument_type: InstrumentType::Crypto,
                note: None,
                intent: watch_intent(),
            })
            .unwrap();

        service
            .add_alert_rule(
                &user(),
                created.watch_id,
                CreateAlertRule {
                    condition: TriggerCondition::MacdGoldenCross,
                    notify_cooldown_minutes: 0,
                    require_confirmation: false,
                },
            )
            .unwrap();
        service
            .add_alert_rule(
                &user(),
                created.watch_id,
                CreateAlertRule {
                    condition: TriggerCondition::CustomRule {
                        description: "breakout_above_range".into(),
                    },
                    notify_cooldown_minutes: 0,
                    require_confirmation: true,
                },
            )
            .unwrap();

        let hits = service
            .evaluate_triggers(TriggerEvaluationInput {
                user_id: user(),
                symbol: "btcusdt".into(),
                occurred_at: utc_now(),
                price_touches_ma20: false,
                macd_golden_cross: true,
                thesis_invalidated: false,
                custom_rule_matches: vec!["breakout_above_range".into()],
            })
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().any(|hit| hit.reason == "macd_golden_cross"));
        assert!(
            hits.iter()
                .any(|hit| hit.reason == "custom_rule:breakout_above_range")
        );
    }

    #[test]
    fn snapshot_round_trip_restores_watch_targets() {
        let service = WatchService::default();
        let watch = service
            .create_watch_target(CreateWatchTarget {
                user_id: user(),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                note: Some("keep an eye".into()),
                intent: watch_intent(),
            })
            .unwrap();

        service
            .add_alert_rule(
                &watch.user_id,
                watch.watch_id,
                CreateAlertRule {
                    condition: TriggerCondition::MacdGoldenCross,
                    notify_cooldown_minutes: 0,
                    require_confirmation: true,
                },
            )
            .unwrap();

        let snapshot = service.export_snapshot().unwrap();
        let serialized = serde_json::to_string(&snapshot).unwrap();
        let deserialized: WatchSnapshot = serde_json::from_str(&serialized).unwrap();

        let restored = WatchService::default();
        restored.import_snapshot(deserialized).unwrap();

        let restored_targets = restored.list_watch_targets(&watch.user_id).unwrap();
        assert_eq!(restored_targets.len(), 1);
        assert_eq!(restored_targets[0].symbol, "NVDA");
        assert_eq!(restored_targets[0].alerts.len(), 1);
    }
}
