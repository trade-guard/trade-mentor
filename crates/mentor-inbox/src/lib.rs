use std::collections::HashMap;

use chrono::{DateTime, Utc};
use mentor_coach::{
    ActionEvaluation, ChallengeReason, CoachingIntervention, DisciplineProfile, InterventionLevel,
};
use mentor_core::{UserId, utc_now};
use mentor_skill::SkillDefinition;
use mentor_watch::{TriggerHit, WatchTarget};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CardPriority {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceFact {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionCard {
    pub card_id: Uuid,
    pub user_id: UserId,
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub priority: CardPriority,
    pub evidence: Vec<EvidenceFact>,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoTradeDecision {
    pub user_id: UserId,
    pub rationale: String,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillScanMatch {
    pub symbol: String,
    pub summary: String,
    pub matched_indicators: Vec<String>,
    pub coach_fit_score: f32,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxSnapshot {
    pub user_id: UserId,
    pub cards: Vec<DecisionCard>,
    pub no_trade: Option<NoTradeDecision>,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct InboxService;

impl InboxService {
    pub fn new() -> Self {
        Self
    }

    pub fn build_action_snapshot(&self, evaluation: &ActionEvaluation) -> InboxSnapshot {
        let mut cards = Vec::new();

        if let Some(intervention) = &evaluation.intervention {
            cards.push(intervention_card(intervention));
        }

        if let Some(case) = evaluation.similarity_cases.first() {
            cards.push(DecisionCard {
                card_id: Uuid::new_v4(),
                user_id: evaluation.profile.user_id.clone(),
                kind: "similarity_case".into(),
                title: format!("{} 和你过去一次动作很像", case.symbol),
                summary: case.summary.clone(),
                priority: if case.similarity_score >= 0.8 {
                    CardPriority::High
                } else {
                    CardPriority::Medium
                },
                evidence: vec![
                    EvidenceFact {
                        label: "相似度".into(),
                        value: format!("{:.0}%", case.similarity_score * 100.0),
                    },
                    EvidenceFact {
                        label: "偏差模式".into(),
                        value: if case.deviation_patterns.is_empty() {
                            "无明显偏差".into()
                        } else {
                            case.deviation_patterns.join("、")
                        },
                    },
                ],
                generated_at: utc_now(),
            });
        }

        if cards.is_empty() {
            cards.push(profile_coach_card(&evaluation.profile));
        }

        let no_trade = evaluation
            .intervention
            .as_ref()
            .and_then(no_trade_from_intervention);

        finalize_snapshot(evaluation.profile.user_id.clone(), cards, no_trade)
    }

    pub fn build_watch_snapshot(&self, user_id: &UserId, hits: &[TriggerHit]) -> InboxSnapshot {
        let cards = hits
            .iter()
            .map(|hit| DecisionCard {
                card_id: Uuid::new_v4(),
                user_id: user_id.clone(),
                kind: "watch_alert".into(),
                title: format!("{} 触发观察提醒", hit.symbol),
                summary: hit.reason.clone(),
                priority: if hit.require_confirmation {
                    CardPriority::High
                } else {
                    CardPriority::Medium
                },
                evidence: vec![
                    EvidenceFact {
                        label: "确认要求".into(),
                        value: if hit.require_confirmation {
                            "需要二次确认".into()
                        } else {
                            "普通提醒".into()
                        },
                    },
                    EvidenceFact {
                        label: "触发时间".into(),
                        value: hit.occurred_at.to_rfc3339(),
                    },
                ],
                generated_at: utc_now(),
            })
            .collect();

        finalize_snapshot(user_id.clone(), cards, None)
    }

    pub fn build_scan_snapshot(
        &self,
        user_id: &UserId,
        skill: &SkillDefinition,
        matches: &[SkillScanMatch],
    ) -> InboxSnapshot {
        let cards = matches
            .iter()
            .map(|matched| DecisionCard {
                card_id: Uuid::new_v4(),
                user_id: user_id.clone(),
                kind: "skill_match".into(),
                title: format!("{} 命中 {}", matched.symbol, skill.name),
                summary: matched.summary.clone(),
                priority: if matched.coach_fit_score >= 0.80 {
                    CardPriority::High
                } else {
                    CardPriority::Medium
                },
                evidence: vec![
                    EvidenceFact {
                        label: "匹配信号".into(),
                        value: matched.matched_indicators.join(", "),
                    },
                    EvidenceFact {
                        label: "教练适配度".into(),
                        value: format!("{:.0}%", matched.coach_fit_score * 100.0),
                    },
                ],
                generated_at: utc_now(),
            })
            .collect::<Vec<_>>();

        let no_trade = if matches.is_empty() {
            Some(NoTradeDecision {
                user_id: user_id.clone(),
                rationale: format!("当前没有符合 {} 的标的，先别勉强出手。", skill.name),
                generated_at: utc_now(),
            })
        } else {
            None
        };

        finalize_snapshot(user_id.clone(), cards, no_trade)
    }

    pub fn build_daily_brief(
        &self,
        user_id: &UserId,
        profile: Option<&DisciplineProfile>,
        watch_targets: &[WatchTarget],
        skills: &[SkillDefinition],
    ) -> InboxSnapshot {
        let mut cards = Vec::new();

        if !watch_targets.is_empty() {
            let mut symbols = watch_targets
                .iter()
                .take(3)
                .map(|target| target.symbol.clone())
                .collect::<Vec<_>>();
            if watch_targets.len() > 3 {
                symbols.push(format!("+{} 更多", watch_targets.len() - 3));
            }

            cards.push(DecisionCard {
                card_id: Uuid::new_v4(),
                user_id: user_id.clone(),
                kind: "daily_watch_brief".into(),
                title: format!("今天先看 {} 个观察对象", watch_targets.len()),
                summary: symbols.join("，"),
                priority: CardPriority::Medium,
                evidence: vec![EvidenceFact {
                    label: "主 setup".into(),
                    value: watch_targets
                        .first()
                        .and_then(|target| target.intent.setup_tag.clone())
                        .unwrap_or_else(|| "未标记".into()),
                }],
                generated_at: utc_now(),
            });
        }

        if !skills.is_empty() {
            cards.push(DecisionCard {
                card_id: Uuid::new_v4(),
                user_id: user_id.clone(),
                kind: "daily_skill_brief".into(),
                title: format!("已激活 {} 个交易剧本", skills.len()),
                summary: skills
                    .iter()
                    .take(3)
                    .map(|skill| skill.name.clone())
                    .collect::<Vec<_>>()
                    .join("，"),
                priority: CardPriority::Low,
                evidence: vec![EvidenceFact {
                    label: "最近剧本".into(),
                    value: skills
                        .first()
                        .and_then(|skill| {
                            skill
                                .compiled_spec
                                .as_ref()
                                .map(|spec| spec.trigger_summary.clone())
                        })
                        .unwrap_or_else(|| "custom prompt trigger".into()),
                }],
                generated_at: utc_now(),
            });
        }

        if let Some(profile) = profile {
            if let Some(pattern) = profile.risky_patterns.first() {
                cards.push(DecisionCard {
                    card_id: Uuid::new_v4(),
                    user_id: user_id.clone(),
                    kind: "discipline_focus".into(),
                    title: "今天最需要防守的纪律问题".into(),
                    summary: pattern.pattern.clone(),
                    priority: CardPriority::High,
                    evidence: vec![EvidenceFact {
                        label: "出现次数".into(),
                        value: pattern.count.to_string(),
                    }],
                    generated_at: utc_now(),
                });
            }
        }

        let no_trade = if cards.is_empty() {
            Some(NoTradeDecision {
                user_id: user_id.clone(),
                rationale: "今天没有新增观察、剧本或风险动作，优先等待高质量机会。".into(),
                generated_at: utc_now(),
            })
        } else {
            None
        };

        finalize_snapshot(user_id.clone(), cards, no_trade)
    }
}

fn finalize_snapshot(
    user_id: UserId,
    cards: Vec<DecisionCard>,
    no_trade: Option<NoTradeDecision>,
) -> InboxSnapshot {
    let mut deduped = HashMap::<(String, String), DecisionCard>::new();
    for card in cards {
        let key = (card.kind.clone(), card.title.clone());
        match deduped.get(&key) {
            Some(existing)
                if priority_weight(existing.priority) >= priority_weight(card.priority) => {}
            _ => {
                deduped.insert(key, card);
            }
        }
    }

    let mut cards = deduped.into_values().collect::<Vec<_>>();
    cards.sort_by(|left, right| {
        priority_weight(right.priority)
            .cmp(&priority_weight(left.priority))
            .then_with(|| right.generated_at.cmp(&left.generated_at))
    });

    InboxSnapshot {
        user_id,
        cards,
        no_trade,
        generated_at: utc_now(),
    }
}

fn intervention_card(intervention: &CoachingIntervention) -> DecisionCard {
    let mut evidence = intervention
        .challenge_reasons
        .iter()
        .map(|reason| EvidenceFact {
            label: "拦截原因".into(),
            value: challenge_reason_label(reason).into(),
        })
        .collect::<Vec<_>>();

    if let Some(counterfactual) = &intervention.counterfactual {
        evidence.push(EvidenceFact {
            label: "最佳替代".into(),
            value: format!("{:?}", counterfactual.best_alternative),
        });
    }

    if let Some(shadow) = &intervention.shadow_alternative {
        evidence.push(EvidenceFact {
            label: "影子替代".into(),
            value: shadow.suggestion.clone(),
        });
    }

    DecisionCard {
        card_id: Uuid::new_v4(),
        user_id: intervention.user_id.clone(),
        kind: "coaching_intervention".into(),
        title: intervention.headline.clone(),
        summary: intervention.message.clone(),
        priority: priority_from_intervention(intervention.level),
        evidence,
        generated_at: intervention.generated_at,
    }
}

fn profile_coach_card(profile: &DisciplineProfile) -> DecisionCard {
    let summary = profile
        .preferred_setups
        .first()
        .map(|setup| {
            format!(
                "你近期更适合专注 {}，历史胜率约 {}%。",
                setup.setup_tag,
                setup.win_rate_pct.round_dp(2)
            )
        })
        .unwrap_or_else(|| "还在积累你的行为样本，先坚持计划化交易。".into());

    DecisionCard {
        card_id: Uuid::new_v4(),
        user_id: profile.user_id.clone(),
        kind: "coach_profile".into(),
        title: "当前教练建议".into(),
        summary,
        priority: CardPriority::Low,
        evidence: vec![EvidenceFact {
            label: "已分析事件".into(),
            value: profile.analyzed_event_count.to_string(),
        }],
        generated_at: utc_now(),
    }
}

fn no_trade_from_intervention(intervention: &CoachingIntervention) -> Option<NoTradeDecision> {
    if matches!(
        intervention.level,
        InterventionLevel::Challenge | InterventionLevel::Redirect
    ) {
        Some(NoTradeDecision {
            user_id: intervention.user_id.clone(),
            rationale: intervention.message.clone(),
            generated_at: utc_now(),
        })
    } else {
        None
    }
}

fn priority_from_intervention(level: InterventionLevel) -> CardPriority {
    match level {
        InterventionLevel::Info => CardPriority::Low,
        InterventionLevel::Warn => CardPriority::Medium,
        InterventionLevel::Challenge => CardPriority::High,
        InterventionLevel::Redirect => CardPriority::Critical,
    }
}

fn priority_weight(priority: CardPriority) -> u8 {
    match priority {
        CardPriority::Low => 0,
        CardPriority::Medium => 1,
        CardPriority::High => 2,
        CardPriority::Critical => 3,
    }
}

fn challenge_reason_label(reason: &ChallengeReason) -> &'static str {
    match reason {
        ChallengeReason::MissingStopLoss => "未设置止损",
        ChallengeReason::StopLossTooWide => "止损过宽",
        ChallengeReason::TakeProfitTooTight => "止盈过近",
        ChallengeReason::RepeatingHighLossPattern => "命中高亏损重复模式",
        ChallengeReason::ShadowBeatsActual => "影子方案优于当前动作",
        ChallengeReason::ConsecutiveRiskOverrides => "连续覆盖风险提醒",
        ChallengeReason::ConflictsWithActivePlan => "当前动作偏离已有交易计划",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentor_coach::{
        ActionEvaluation, BestAlternative, CoachingIntervention, CoachingInterventionStatus,
        CounterfactualRecord, DisciplineProfile, PatternStat, ProfileInsight, SetupStat,
        SimilarityCase,
    };
    use mentor_skill::{ExecutionMode, WorkflowStrategy};
    use rust_decimal::Decimal;

    fn sample_user() -> UserId {
        UserId("u1".into())
    }

    fn sample_profile() -> DisciplineProfile {
        DisciplineProfile {
            user_id: sample_user(),
            analyzed_event_count: 12,
            episode_count: 4,
            typical_stop_loss_pct: Some(Decimal::new(3, 0)),
            typical_take_profit_pct: Some(Decimal::new(8, 0)),
            preferred_setups: vec![SetupStat {
                setup_tag: "MA20_PULLBACK".into(),
                appearances: 3,
                win_rate_pct: Decimal::new(67, 0),
            }],
            risky_patterns: vec![PatternStat {
                pattern: "missing_stop_loss".into(),
                count: 2,
            }],
            emotional_weaknesses: vec!["怕踏空".into()],
            profile_timeline: vec![ProfileInsight {
                summary: "sample".into(),
                evidence: vec!["sample".into()],
                generated_at: utc_now(),
            }],
            last_updated_at: utc_now(),
        }
    }

    #[test]
    fn action_snapshot_creates_no_trade_for_challenge() {
        let service = InboxService::new();
        let evaluation = ActionEvaluation {
            profile: sample_profile(),
            similarity_cases: vec![SimilarityCase {
                episode_id: Uuid::new_v4(),
                symbol: "NVDA".into(),
                setup_tag: Some("MA20_PULLBACK".into()),
                similarity_score: 0.9,
                summary: "你过去在这里容易追高".into(),
                matched_reasons: vec!["same_setup".into()],
                actual_pnl_pct: Some(Decimal::new(-5, 0)),
                shadow_pnl_pct: Some(Decimal::new(2, 0)),
                plan_outcome_pct: Some(Decimal::new(4, 0)),
                deviation_patterns: vec!["chasing_high".into()],
            }],
            counterfactual: Some(CounterfactualRecord {
                actual_outcome_pct: Some(Decimal::new(-5, 0)),
                plan_outcome_pct: Some(Decimal::new(4, 0)),
                shadow_outcome_pct: Some(Decimal::new(2, 0)),
                best_alternative: BestAlternative::Plan,
                delta_vs_best_pct: Some(Decimal::new(9, 0)),
            }),
            intervention: Some(CoachingIntervention {
                intervention_id: Uuid::new_v4(),
                user_id: sample_user(),
                symbol: "NVDA".into(),
                level: InterventionLevel::Challenge,
                challenge_reasons: vec![ChallengeReason::MissingStopLoss],
                headline: "先别急着追".into(),
                message: "这次动作没有止损，建议先停一下。".into(),
                similarity_cases: Vec::new(),
                counterfactual: None,
                shadow_alternative: None,
                requires_confirmation: true,
                status: CoachingInterventionStatus::Draft,
                generated_at: utc_now(),
            }),
        };

        let snapshot = service.build_action_snapshot(&evaluation);
        assert!(!snapshot.cards.is_empty());
        assert!(snapshot.no_trade.is_some());
    }

    #[test]
    fn scan_snapshot_returns_no_trade_when_empty() {
        let service = InboxService::new();
        let snapshot = service.build_scan_snapshot(
            &sample_user(),
            &SkillDefinition {
                skill_id: Uuid::new_v4(),
                user_id: sample_user(),
                name: "MA20 剧本".into(),
                prompt: "MA20".into(),
                workflow_steps: Vec::new(),
                allowed_tools: Vec::new(),
                output_schema: serde_json::json!({}),
                risk_policy: "STRICT_COACHING".into(),
                eval_cases: Vec::new(),
                compiled_spec: None,
                workflow_strategy: WorkflowStrategy {
                    name: "default".into(),
                    description: "default workflow".into(),
                    primary_steps: Vec::new(),
                    fallback_steps: Vec::new(),
                    created_at: utc_now(),
                },
                default_execution_mode: ExecutionMode::Manual,
                created_at: utc_now(),
            },
            &[],
        );

        assert!(snapshot.cards.is_empty());
        assert!(snapshot.no_trade.is_some());
    }

    #[test]
    fn daily_brief_dedupes_and_prioritizes_cards() {
        let service = InboxService::new();
        let snapshot = service.build_daily_brief(&sample_user(), Some(&sample_profile()), &[], &[]);
        assert_eq!(snapshot.cards.len(), 1);
        assert_eq!(snapshot.cards[0].priority, CardPriority::High);
    }
}
