use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use mentor_core::{InstrumentType, MentorError, MentorResult, PositionSide, UserId, utc_now};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HoldingDraft {
    pub draft_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub side: PositionSide,
    pub quantity: Option<Decimal>,
    pub entry_price: Option<Decimal>,
    pub stop_loss: Option<Decimal>,
    pub take_profit: Option<Decimal>,
    pub account_label: Option<String>,
    pub setup_tag: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HoldingLot {
    pub holding_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub side: PositionSide,
    pub quantity: Decimal,
    pub entry_price: Decimal,
    pub stop_loss: Option<Decimal>,
    pub take_profit: Option<Decimal>,
    pub setup_tag: Option<String>,
    pub committed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TradePlanStatus {
    Draft,
    Active,
    Cancelled,
    Closed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradePlan {
    pub plan_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub side: PositionSide,
    pub planned_entry_price: Decimal,
    pub planned_stop_loss: Option<Decimal>,
    pub planned_take_profit: Option<Decimal>,
    pub setup_tag: Option<String>,
    pub status: TradePlanStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowOutcome {
    pub shadow_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub setup_tag: Option<String>,
    pub actual_pnl_pct: Option<Decimal>,
    pub shadow_pnl_pct: Option<Decimal>,
    pub closed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlanDeviationKind {
    MissingStopLoss,
    TakeProfitTooEarly,
    RevengeTrade,
    ChasingHigh,
    OverrideRisk,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanDeviation {
    pub deviation_id: Uuid,
    pub user_id: UserId,
    pub symbol: String,
    pub setup_tag: Option<String>,
    pub kind: PlanDeviationKind,
    pub expected: String,
    pub actual: String,
    pub severity: u8,
    pub detected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTradePlanRequest {
    pub user_id: UserId,
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub side: PositionSide,
    pub planned_entry_price: Decimal,
    pub planned_stop_loss: Option<Decimal>,
    pub planned_take_profit: Option<Decimal>,
    pub setup_tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateTradePlanRequest {
    pub planned_entry_price: Option<Decimal>,
    pub planned_stop_loss: Option<Decimal>,
    pub planned_take_profit: Option<Decimal>,
    pub setup_tag: Option<String>,
    pub status: Option<TradePlanStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateHoldingDraftRequest {
    pub user_id: UserId,
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub side: PositionSide,
    pub quantity: Option<Decimal>,
    pub entry_price: Option<Decimal>,
    pub stop_loss: Option<Decimal>,
    pub take_profit: Option<Decimal>,
    pub account_label: Option<String>,
    pub setup_tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitHoldingDraftRequest {
    pub quantity: Decimal,
    pub entry_price: Decimal,
    pub stop_loss: Option<Decimal>,
    pub take_profit: Option<Decimal>,
    pub account_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordPlanDeviationRequest {
    pub user_id: UserId,
    pub symbol: String,
    pub setup_tag: Option<String>,
    pub kind: PlanDeviationKind,
    pub expected: String,
    pub actual: String,
    pub severity: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordShadowOutcomeRequest {
    pub user_id: UserId,
    pub symbol: String,
    pub setup_tag: Option<String>,
    pub actual_pnl_pct: Option<Decimal>,
    pub shadow_pnl_pct: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeSnapshot {
    pub plans_by_user: HashMap<String, Vec<TradePlan>>,
    pub drafts: HashMap<Uuid, HoldingDraft>,
    pub lots_by_user: HashMap<String, Vec<HoldingLot>>,
    pub deviations_by_user: HashMap<String, Vec<PlanDeviation>>,
    pub shadows_by_user: HashMap<String, Vec<ShadowOutcome>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeContextSnapshot {
    pub user_id: UserId,
    pub symbol: String,
    pub active_plan: Option<TradePlan>,
    pub open_drafts: Vec<HoldingDraft>,
    pub holdings: Vec<HoldingLot>,
    pub recent_deviations: Vec<PlanDeviation>,
    pub recent_shadow_outcomes: Vec<ShadowOutcome>,
    pub override_risk_streak: u32,
}

#[derive(Debug, Default)]
struct TradeRepository {
    plans_by_user: HashMap<String, HashMap<Uuid, TradePlan>>,
    plan_index: HashMap<Uuid, String>,
    drafts: HashMap<Uuid, HoldingDraft>,
    lots_by_user: HashMap<String, Vec<HoldingLot>>,
    deviations_by_user: HashMap<String, Vec<PlanDeviation>>,
    shadows_by_user: HashMap<String, Vec<ShadowOutcome>>,
}

#[derive(Debug, Clone)]
pub struct TradeService {
    repo: Arc<RwLock<TradeRepository>>,
}

impl Default for TradeService {
    fn default() -> Self {
        Self {
            repo: Arc::new(RwLock::new(TradeRepository::default())),
        }
    }
}

impl TradeService {
    pub fn create_plan(&self, request: CreateTradePlanRequest) -> MentorResult<TradePlan> {
        let symbol = normalized_symbol(&request.symbol)?;
        validate_plan_prices(
            request.side,
            request.planned_entry_price,
            request.planned_stop_loss,
            request.planned_take_profit,
        )?;

        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        let key = request.user_id.0.clone();
        let bucket = repo.plans_by_user.entry(key.clone()).or_default();
        if bucket
            .values()
            .any(|plan| plan.symbol == symbol && matches!(plan.status, TradePlanStatus::Active))
        {
            return Err(MentorError::Conflict(format!(
                "active plan for symbol {symbol} already exists"
            )));
        }

        let plan = TradePlan {
            plan_id: Uuid::new_v4(),
            user_id: request.user_id.clone(),
            symbol: symbol.clone(),
            instrument_type: request.instrument_type,
            side: request.side,
            planned_entry_price: request.planned_entry_price,
            planned_stop_loss: request.planned_stop_loss,
            planned_take_profit: request.planned_take_profit,
            setup_tag: request.setup_tag,
            status: TradePlanStatus::Active,
            created_at: utc_now(),
        };

        bucket.insert(plan.plan_id, plan.clone());
        repo.plan_index.insert(plan.plan_id, key);
        Ok(plan)
    }

    pub fn list_plans(
        &self,
        user_id: &UserId,
        status: Option<TradePlanStatus>,
    ) -> MentorResult<Vec<TradePlan>> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;
        let plans = repo
            .plans_by_user
            .get(&user_id.0)
            .map(|bucket| bucket.values().cloned().collect::<Vec<_>>())
            .unwrap_or_default();

        let mut filtered = plans;
        if let Some(status_filter) = status {
            filtered.retain(|plan| plan.status == status_filter);
        }
        filtered.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(filtered)
    }

    fn fetch_plan_mut(repo: &mut TradeRepository, plan_id: Uuid) -> MentorResult<&mut TradePlan> {
        let key = repo
            .plan_index
            .get(&plan_id)
            .ok_or_else(|| MentorError::NotFound(format!("plan {plan_id} not found")))?
            .clone();
        let bucket = repo
            .plans_by_user
            .get_mut(&key)
            .ok_or_else(|| MentorError::NotFound(format!("plan {plan_id} not found")))?;
        bucket
            .get_mut(&plan_id)
            .ok_or_else(|| MentorError::NotFound(format!("plan {plan_id} not found")))
    }

    pub fn update_plan(
        &self,
        plan_id: Uuid,
        request: UpdateTradePlanRequest,
    ) -> MentorResult<TradePlan> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        let plan = Self::fetch_plan_mut(&mut repo, plan_id)?;
        if matches!(
            plan.status,
            TradePlanStatus::Cancelled | TradePlanStatus::Closed
        ) {
            return Err(MentorError::Conflict("cannot update finished plan".into()));
        }

        if let Some(status) = request.status {
            plan.status = status;
        }
        let entry_price = request
            .planned_entry_price
            .unwrap_or(plan.planned_entry_price);
        let stop_loss = request.planned_stop_loss.or(plan.planned_stop_loss);
        let take_profit = request.planned_take_profit.or(plan.planned_take_profit);

        validate_plan_prices(plan.side, entry_price, stop_loss, take_profit)?;

        plan.planned_entry_price = entry_price;
        plan.planned_stop_loss = stop_loss;
        plan.planned_take_profit = take_profit;
        if let Some(setup) = request.setup_tag {
            plan.setup_tag = Some(setup);
        }

        Ok(plan.clone())
    }

    pub fn cancel_plan(&self, plan_id: Uuid) -> MentorResult<TradePlan> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        let plan = Self::fetch_plan_mut(&mut repo, plan_id)?;
        plan.status = TradePlanStatus::Cancelled;
        Ok(plan.clone())
    }

    pub fn create_holding_draft(
        &self,
        request: CreateHoldingDraftRequest,
    ) -> MentorResult<HoldingDraft> {
        let symbol = normalized_symbol(&request.symbol)?;
        if let Some(entry_price) = request.entry_price {
            validate_plan_prices(
                request.side,
                entry_price,
                request.stop_loss,
                request.take_profit,
            )?;
        }

        let draft = HoldingDraft {
            draft_id: Uuid::new_v4(),
            user_id: request.user_id.clone(),
            symbol,
            instrument_type: request.instrument_type,
            side: request.side,
            quantity: request.quantity,
            entry_price: request.entry_price,
            stop_loss: request.stop_loss,
            take_profit: request.take_profit,
            account_label: request.account_label,
            setup_tag: request.setup_tag,
            created_at: utc_now(),
        };

        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;
        repo.drafts.insert(draft.draft_id, draft.clone());
        Ok(draft)
    }

    pub fn commit_holding_draft(
        &self,
        draft_id: Uuid,
        request: CommitHoldingDraftRequest,
    ) -> MentorResult<HoldingLot> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        let draft = repo
            .drafts
            .remove(&draft_id)
            .ok_or_else(|| MentorError::NotFound(format!("draft {draft_id} not found")))?;

        validate_plan_prices(
            draft.side,
            request.entry_price,
            request.stop_loss,
            request.take_profit,
        )?;

        let lot = HoldingLot {
            holding_id: Uuid::new_v4(),
            user_id: draft.user_id.clone(),
            symbol: draft.symbol,
            instrument_type: draft.instrument_type,
            side: draft.side,
            quantity: request.quantity,
            entry_price: request.entry_price,
            stop_loss: request.stop_loss,
            take_profit: request.take_profit,
            setup_tag: draft.setup_tag,
            committed_at: utc_now(),
        };

        repo.lots_by_user
            .entry(draft.user_id.0.clone())
            .or_default()
            .push(lot.clone());
        Ok(lot)
    }

    pub fn list_holding_lots(&self, user_id: &UserId) -> MentorResult<Vec<HoldingLot>> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;
        Ok(repo
            .lots_by_user
            .get(&user_id.0)
            .cloned()
            .unwrap_or_default())
    }

    pub fn record_plan_deviation(
        &self,
        request: RecordPlanDeviationRequest,
    ) -> MentorResult<PlanDeviation> {
        if request.severity == 0 || request.severity > 100 {
            return Err(MentorError::InvalidInput(
                "severity must be between 1 and 100".into(),
            ));
        }

        let deviation = PlanDeviation {
            deviation_id: Uuid::new_v4(),
            user_id: request.user_id.clone(),
            symbol: normalized_symbol(&request.symbol)?,
            setup_tag: request.setup_tag,
            kind: request.kind,
            expected: request.expected,
            actual: request.actual,
            severity: request.severity,
            detected_at: utc_now(),
        };

        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        repo.deviations_by_user
            .entry(request.user_id.0.clone())
            .or_default()
            .push(deviation.clone());
        Ok(deviation)
    }

    pub fn record_shadow_outcome(
        &self,
        request: RecordShadowOutcomeRequest,
    ) -> MentorResult<ShadowOutcome> {
        let symbol = normalized_symbol(&request.symbol)?;
        let outcome = ShadowOutcome {
            shadow_id: Uuid::new_v4(),
            user_id: request.user_id.clone(),
            symbol,
            setup_tag: request.setup_tag,
            actual_pnl_pct: request.actual_pnl_pct,
            shadow_pnl_pct: request.shadow_pnl_pct,
            closed_at: utc_now(),
        };

        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        repo.shadows_by_user
            .entry(request.user_id.0.clone())
            .or_default()
            .push(outcome.clone());
        Ok(outcome)
    }

    pub fn list_plan_deviations(&self, user_id: &UserId) -> MentorResult<Vec<PlanDeviation>> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;
        Ok(repo
            .deviations_by_user
            .get(&user_id.0)
            .cloned()
            .unwrap_or_default())
    }

    pub fn list_shadow_outcomes(&self, user_id: &UserId) -> MentorResult<Vec<ShadowOutcome>> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;
        Ok(repo
            .shadows_by_user
            .get(&user_id.0)
            .cloned()
            .unwrap_or_default())
    }

    pub fn get_symbol_context(
        &self,
        user_id: &UserId,
        symbol: &str,
    ) -> MentorResult<TradeContextSnapshot> {
        let symbol = normalized_symbol(symbol)?;
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        let active_plan = repo
            .plans_by_user
            .get(&user_id.0)
            .and_then(|bucket| {
                bucket.values().find(|plan| {
                    plan.symbol == symbol && matches!(plan.status, TradePlanStatus::Active)
                })
            })
            .cloned();

        let mut open_drafts = repo
            .drafts
            .values()
            .filter(|draft| draft.user_id.0 == user_id.0 && draft.symbol == symbol)
            .cloned()
            .collect::<Vec<_>>();
        open_drafts.sort_by(|left, right| right.created_at.cmp(&left.created_at));

        let holdings = repo
            .lots_by_user
            .get(&user_id.0)
            .map(|lots| {
                let mut filtered = lots
                    .iter()
                    .filter(|lot| lot.symbol == symbol)
                    .cloned()
                    .collect::<Vec<_>>();
                filtered.reverse();
                filtered
            })
            .unwrap_or_default();

        let recent_deviations = repo
            .deviations_by_user
            .get(&user_id.0)
            .map(|deviations| {
                let mut filtered = deviations
                    .iter()
                    .filter(|deviation| deviation.symbol == symbol)
                    .cloned()
                    .collect::<Vec<_>>();
                filtered.reverse();
                filtered
            })
            .unwrap_or_default();

        let recent_shadow_outcomes = repo
            .shadows_by_user
            .get(&user_id.0)
            .map(|outcomes| {
                let mut filtered = outcomes
                    .iter()
                    .filter(|outcome| outcome.symbol == symbol)
                    .cloned()
                    .collect::<Vec<_>>();
                filtered.reverse();
                filtered
            })
            .unwrap_or_default();

        let override_risk_streak = recent_deviations
            .iter()
            .take_while(|deviation| matches!(deviation.kind, PlanDeviationKind::OverrideRisk))
            .count() as u32;

        Ok(TradeContextSnapshot {
            user_id: user_id.clone(),
            symbol,
            active_plan,
            open_drafts,
            holdings,
            recent_deviations,
            recent_shadow_outcomes,
            override_risk_streak,
        })
    }

    pub fn export_snapshot(&self) -> MentorResult<TradeSnapshot> {
        let repo = self
            .repo
            .read()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        let mut plans_by_user = HashMap::new();
        for (user, bucket) in &repo.plans_by_user {
            let mut plans = bucket.values().cloned().collect::<Vec<_>>();
            plans.sort_by(|left, right| left.created_at.cmp(&right.created_at));
            plans_by_user.insert(user.clone(), plans);
        }

        Ok(TradeSnapshot {
            plans_by_user,
            drafts: repo.drafts.clone(),
            lots_by_user: repo.lots_by_user.clone(),
            deviations_by_user: repo.deviations_by_user.clone(),
            shadows_by_user: repo.shadows_by_user.clone(),
        })
    }

    pub fn import_snapshot(&self, snapshot: TradeSnapshot) -> MentorResult<()> {
        let mut repo = self
            .repo
            .write()
            .map_err(|_| MentorError::Storage("trade repository poisoned".into()))?;

        repo.plans_by_user.clear();
        repo.plan_index.clear();
        repo.drafts.clear();
        repo.lots_by_user.clear();
        repo.deviations_by_user.clear();
        repo.shadows_by_user.clear();

        for (user, plans) in snapshot.plans_by_user {
            let mut bucket = HashMap::new();
            for plan in plans {
                repo.plan_index.insert(plan.plan_id, user.clone());
                bucket.insert(plan.plan_id, plan);
            }
            repo.plans_by_user.insert(user, bucket);
        }

        repo.drafts = snapshot.drafts;
        repo.lots_by_user = snapshot.lots_by_user;
        repo.deviations_by_user = snapshot.deviations_by_user;
        repo.shadows_by_user = snapshot.shadows_by_user;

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

fn validate_plan_prices(
    side: PositionSide,
    entry_price: Decimal,
    stop_loss: Option<Decimal>,
    take_profit: Option<Decimal>,
) -> MentorResult<()> {
    if entry_price <= Decimal::ZERO {
        return Err(MentorError::InvalidInput(
            "entry price must be positive".into(),
        ));
    }

    if let Some(stop) = stop_loss {
        let stop_valid = match side {
            PositionSide::Long => stop < entry_price,
            PositionSide::Short => stop > entry_price,
        };
        if !stop_valid {
            return Err(MentorError::InvalidInput(match side {
                PositionSide::Long => "stop loss for long must be below entry".into(),
                PositionSide::Short => "stop loss for short must be above entry".into(),
            }));
        }
        if distance_ratio(entry_price, stop) > Decimal::from(10u8) {
            return Err(MentorError::InvalidInput(
                "stop loss is unreasonably far".into(),
            ));
        }
    }

    if let Some(target) = take_profit {
        let take_valid = match side {
            PositionSide::Long => target > entry_price,
            PositionSide::Short => target < entry_price,
        };
        if !take_valid {
            return Err(MentorError::InvalidInput(match side {
                PositionSide::Long => "take profit for long must be above entry".into(),
                PositionSide::Short => "take profit for short must be below entry".into(),
            }));
        }
        if distance_ratio(entry_price, target) > Decimal::from(20u8) {
            return Err(MentorError::InvalidInput(
                "take profit is unreasonably far".into(),
            ));
        }
    }

    Ok(())
}

fn distance_ratio(entry_price: Decimal, other_price: Decimal) -> Decimal {
    (entry_price - other_price).abs() / entry_price
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentor_core::InstrumentType;
    use rust_decimal_macros::dec;
    use serde_json;

    fn sample_user() -> UserId {
        UserId("user-x".into())
    }

    #[test]
    fn creating_plan_requires_unique_active_symbol() {
        let service = TradeService::default();
        let base = CreateTradePlanRequest {
            user_id: sample_user(),
            symbol: "nvda".into(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            planned_entry_price: dec!(500),
            planned_stop_loss: Some(dec!(480)),
            planned_take_profit: Some(dec!(520)),
            setup_tag: Some("pullback".into()),
        };
        let _first = service.create_plan(base.clone()).unwrap();
        let second_err = service.create_plan(base).unwrap_err();
        assert!(matches!(second_err, MentorError::Conflict(_)));
    }

    #[test]
    fn update_plan_allows_stop_take_adjustment() {
        let service = TradeService::default();
        let request = CreateTradePlanRequest {
            user_id: sample_user(),
            symbol: "aapl".into(),
            instrument_type: InstrumentType::Stock,
            side: PositionSide::Long,
            planned_entry_price: dec!(160),
            planned_stop_loss: Some(dec!(155)),
            planned_take_profit: Some(dec!(170)),
            setup_tag: None,
        };
        let plan = service.create_plan(request).unwrap();
        let updated = service
            .update_plan(
                plan.plan_id,
                UpdateTradePlanRequest {
                    planned_entry_price: Some(dec!(162)),
                    planned_stop_loss: Some(dec!(158)),
                    planned_take_profit: Some(dec!(175)),
                    setup_tag: Some("momentum".into()),
                    status: None,
                },
            )
            .unwrap();
        assert_eq!(updated.setup_tag.as_deref(), Some("momentum"));
        assert_eq!(updated.planned_entry_price, dec!(162));
    }

    #[test]
    fn cancel_plan_changes_status() {
        let service = TradeService::default();
        let plan = service
            .create_plan(CreateTradePlanRequest {
                user_id: sample_user(),
                symbol: "msft".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                planned_entry_price: dec!(300),
                planned_stop_loss: Some(dec!(295)),
                planned_take_profit: Some(dec!(310)),
                setup_tag: None,
            })
            .unwrap();
        let cancelled = service.cancel_plan(plan.plan_id).unwrap();
        assert!(matches!(cancelled.status, TradePlanStatus::Cancelled));
    }

    #[test]
    fn holding_draft_commit_creates_lot() {
        let service = TradeService::default();
        let draft = service
            .create_holding_draft(CreateHoldingDraftRequest {
                user_id: sample_user(),
                symbol: "nvda".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                quantity: Some(dec!(10)),
                entry_price: Some(dec!(600)),
                stop_loss: Some(dec!(580)),
                take_profit: Some(dec!(630)),
                account_label: Some("main".into()),
                setup_tag: Some("breakout".into()),
            })
            .unwrap();
        let lot = service
            .commit_holding_draft(
                draft.draft_id,
                CommitHoldingDraftRequest {
                    quantity: dec!(10),
                    entry_price: dec!(600),
                    stop_loss: Some(dec!(580)),
                    take_profit: Some(dec!(630)),
                    account_label: Some("main".into()),
                },
            )
            .unwrap();
        let lots = service.list_holding_lots(&sample_user()).unwrap();
        assert_eq!(lots.len(), 1);
        assert_eq!(lots[0].symbol, lot.symbol);
    }

    #[test]
    fn deviations_and_shadow_outcomes_recorded() {
        let service = TradeService::default();
        let deviation = service
            .record_plan_deviation(RecordPlanDeviationRequest {
                user_id: sample_user(),
                symbol: "nvda".into(),
                setup_tag: None,
                kind: PlanDeviationKind::MissingStopLoss,
                expected: "use stop".into(),
                actual: "no stop".into(),
                severity: 20,
            })
            .unwrap();
        let deviations = service.list_plan_deviations(&sample_user()).unwrap();
        assert_eq!(deviations.len(), 1);
        assert_eq!(deviations[0].deviation_id, deviation.deviation_id);

        let outcome = service
            .record_shadow_outcome(RecordShadowOutcomeRequest {
                user_id: sample_user(),
                symbol: "nvda".into(),
                setup_tag: None,
                actual_pnl_pct: Some(dec!(0)),
                shadow_pnl_pct: Some(dec!(1)),
            })
            .unwrap();
        let shadows = service.list_shadow_outcomes(&sample_user()).unwrap();
        assert_eq!(shadows.len(), 1);
        assert_eq!(shadows[0].shadow_id, outcome.shadow_id);
    }

    #[test]
    fn short_plan_accepts_inverse_stop_and_take_levels() {
        let service = TradeService::default();
        let plan = service
            .create_plan(CreateTradePlanRequest {
                user_id: sample_user(),
                symbol: "tsla".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Short,
                planned_entry_price: dec!(250),
                planned_stop_loss: Some(dec!(260)),
                planned_take_profit: Some(dec!(230)),
                setup_tag: Some("fade".into()),
            })
            .unwrap();

        assert_eq!(plan.planned_stop_loss, Some(dec!(260)));
        assert_eq!(plan.planned_take_profit, Some(dec!(230)));
    }

    #[test]
    fn trade_service_snapshot_round_trip_preserves_state() {
        let service = TradeService::default();
        let user = sample_user();

        let plan = service
            .create_plan(CreateTradePlanRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                planned_entry_price: dec!(500),
                planned_stop_loss: Some(dec!(480)),
                planned_take_profit: Some(dec!(520)),
                setup_tag: Some("entry".into()),
            })
            .unwrap();

        let committed_draft = service
            .create_holding_draft(CreateHoldingDraftRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                quantity: Some(dec!(10)),
                entry_price: Some(dec!(500)),
                stop_loss: Some(dec!(480)),
                take_profit: Some(dec!(520)),
                account_label: Some("main".into()),
                setup_tag: Some("entry".into()),
            })
            .unwrap();

        service
            .commit_holding_draft(
                committed_draft.draft_id,
                CommitHoldingDraftRequest {
                    quantity: dec!(10),
                    entry_price: dec!(500),
                    stop_loss: Some(dec!(480)),
                    take_profit: Some(dec!(520)),
                    account_label: Some("main".into()),
                },
            )
            .unwrap();

        let _pending_draft = service
            .create_holding_draft(CreateHoldingDraftRequest {
                user_id: user.clone(),
                symbol: "TSLA".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                quantity: Some(dec!(5)),
                entry_price: Some(dec!(200)),
                stop_loss: Some(dec!(190)),
                take_profit: Some(dec!(220)),
                account_label: None,
                setup_tag: Some("gap".into()),
            })
            .unwrap();

        service
            .record_plan_deviation(RecordPlanDeviationRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                setup_tag: Some("entry".into()),
                kind: PlanDeviationKind::OverrideRisk,
                expected: "respect stop".into(),
                actual: "ignored stop".into(),
                severity: 30,
            })
            .unwrap();

        service
            .record_shadow_outcome(RecordShadowOutcomeRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                setup_tag: Some("entry".into()),
                actual_pnl_pct: Some(dec!(-1)),
                shadow_pnl_pct: Some(dec!(0)),
            })
            .unwrap();

        let snapshot = service.export_snapshot().unwrap();
        assert_eq!(snapshot.drafts.len(), 1);

        let serialized = serde_json::to_string(&snapshot).unwrap();
        let deserialized: TradeSnapshot = serde_json::from_str(&serialized).unwrap();

        let restored = TradeService::default();
        restored.import_snapshot(deserialized).unwrap();

        let restored_plans = restored.list_plans(&user, None).unwrap();
        assert_eq!(restored_plans.len(), 1);
        assert_eq!(restored_plans[0].symbol, plan.symbol);

        let lots = restored.list_holding_lots(&user).unwrap();
        assert_eq!(lots.len(), 1);
        assert_eq!(lots[0].symbol, "NVDA");

        let deviations = restored.list_plan_deviations(&user).unwrap();
        assert_eq!(deviations.len(), 1);

        let shadows = restored.list_shadow_outcomes(&user).unwrap();
        assert_eq!(shadows.len(), 1);

        restored
            .update_plan(
                plan.plan_id,
                UpdateTradePlanRequest {
                    planned_entry_price: Some(dec!(510)),
                    planned_stop_loss: None,
                    planned_take_profit: None,
                    setup_tag: None,
                    status: None,
                },
            )
            .unwrap();
    }

    #[test]
    fn symbol_context_aggregates_active_plan_and_recent_risk_state() {
        let service = TradeService::default();
        let user = sample_user();

        let plan = service
            .create_plan(CreateTradePlanRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                planned_entry_price: dec!(500),
                planned_stop_loss: Some(dec!(480)),
                planned_take_profit: Some(dec!(540)),
                setup_tag: Some("pullback".into()),
            })
            .unwrap();

        let committed_draft = service
            .create_holding_draft(CreateHoldingDraftRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                quantity: Some(dec!(10)),
                entry_price: Some(dec!(500)),
                stop_loss: Some(dec!(480)),
                take_profit: Some(dec!(540)),
                account_label: Some("main".into()),
                setup_tag: Some("pullback".into()),
            })
            .unwrap();
        service
            .commit_holding_draft(
                committed_draft.draft_id,
                CommitHoldingDraftRequest {
                    quantity: dec!(10),
                    entry_price: dec!(500),
                    stop_loss: Some(dec!(480)),
                    take_profit: Some(dec!(540)),
                    account_label: Some("main".into()),
                },
            )
            .unwrap();

        service
            .create_holding_draft(CreateHoldingDraftRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                instrument_type: InstrumentType::Stock,
                side: PositionSide::Long,
                quantity: Some(dec!(5)),
                entry_price: Some(dec!(505)),
                stop_loss: Some(dec!(485)),
                take_profit: Some(dec!(545)),
                account_label: Some("swing".into()),
                setup_tag: Some("pullback".into()),
            })
            .unwrap();

        service
            .record_plan_deviation(RecordPlanDeviationRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                setup_tag: Some("pullback".into()),
                kind: PlanDeviationKind::OverrideRisk,
                expected: "respect the stop".into(),
                actual: "overrode once".into(),
                severity: 40,
            })
            .unwrap();
        service
            .record_plan_deviation(RecordPlanDeviationRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                setup_tag: Some("pullback".into()),
                kind: PlanDeviationKind::OverrideRisk,
                expected: "respect the stop".into(),
                actual: "overrode twice".into(),
                severity: 45,
            })
            .unwrap();
        service
            .record_shadow_outcome(RecordShadowOutcomeRequest {
                user_id: user.clone(),
                symbol: "NVDA".into(),
                setup_tag: Some("pullback".into()),
                actual_pnl_pct: Some(dec!(-6)),
                shadow_pnl_pct: Some(dec!(4)),
            })
            .unwrap();

        let context = service.get_symbol_context(&user, "nvda").unwrap();
        assert_eq!(context.symbol, "NVDA");
        assert_eq!(
            context.active_plan.as_ref().map(|item| item.plan_id),
            Some(plan.plan_id)
        );
        assert_eq!(context.holdings.len(), 1);
        assert_eq!(context.open_drafts.len(), 1);
        assert_eq!(context.recent_deviations.len(), 2);
        assert_eq!(context.recent_shadow_outcomes.len(), 1);
        assert_eq!(context.override_risk_streak, 2);
    }
}
