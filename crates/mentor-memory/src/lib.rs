use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use mentor_core::{MentorError, MentorResult, UserId, utc_now};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedTrait {
    pub name: String,
    pub score: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserDna {
    pub user_id: UserId,
    pub strengths: Vec<RankedTrait>,
    pub weaknesses: Vec<RankedTrait>,
    pub preferred_setups: Vec<RankedTrait>,
    pub last_updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhostMemory {
    pub memory_id: String,
    pub user_id: UserId,
    pub symbol: String,
    pub summary: String,
    pub pain_score: Decimal,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextSummary {
    pub user_id: UserId,
    pub summary: String,
    pub evidence: Vec<String>,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySnapshot {
    pub ghosts: HashMap<String, Vec<GhostMemory>>,
    pub summaries: HashMap<String, ContextSummary>,
}

#[derive(Debug, Clone)]
pub struct MemoryService {
    ghosts: Arc<RwLock<HashMap<String, Vec<GhostMemory>>>>,
    summaries: Arc<RwLock<HashMap<String, ContextSummary>>>,
}

impl MemoryService {
    pub fn new() -> Self {
        Self {
            ghosts: Arc::new(RwLock::new(HashMap::new())),
            summaries: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn export_snapshot(&self) -> MentorResult<MemorySnapshot> {
        let ghosts = self
            .ghosts
            .read()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;
        let summaries = self
            .summaries
            .read()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;

        Ok(MemorySnapshot {
            ghosts: ghosts.clone(),
            summaries: summaries.clone(),
        })
    }

    pub fn restore_snapshot(&self, snapshot: MemorySnapshot) -> MentorResult<()> {
        let mut ghosts = self
            .ghosts
            .write()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;
        let mut summaries = self
            .summaries
            .write()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;

        *ghosts = snapshot.ghosts;
        *summaries = snapshot.summaries;
        Ok(())
    }

    pub fn record_ghost(&self, ghost: GhostMemory) -> MentorResult<()> {
        let mut ghosts = self
            .ghosts
            .write()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;
        ghosts
            .entry(ghost.user_id.0.clone())
            .or_default()
            .push(ghost);
        Ok(())
    }

    pub fn list_ghosts(&self, user_id: &UserId) -> MentorResult<Vec<GhostMemory>> {
        let ghosts = self
            .ghosts
            .read()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;
        Ok(ghosts
            .get(&user_id.0)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect())
    }

    pub fn list_ghosts_by_symbol(
        &self,
        user_id: &UserId,
        symbol: &str,
    ) -> MentorResult<Vec<GhostMemory>> {
        let normalized = symbol.trim().to_uppercase();
        Ok(self
            .list_ghosts(user_id)?
            .into_iter()
            .filter(|ghost| ghost.symbol.eq_ignore_ascii_case(&normalized))
            .collect())
    }

    pub fn synthesize_user_dna(&self, user_id: &UserId) -> MentorResult<UserDna> {
        let ghosts = self.list_ghosts(user_id)?;
        if ghosts.is_empty() {
            return Err(MentorError::NotFound(format!(
                "no ghost memories for {}",
                user_id.0
            )));
        }

        let strengths = rank_by_pain(&ghosts, 3, true);
        let weaknesses = rank_by_pain(&ghosts, 3, false);
        let preferred_setups = build_preferred_setups(&ghosts);
        let dna = UserDna {
            user_id: user_id.clone(),
            strengths,
            weaknesses,
            preferred_setups,
            last_updated_at: utc_now(),
        };
        Ok(dna)
    }

    pub fn create_context_summary(
        &self,
        user_id: &UserId,
        evidence: Vec<String>,
    ) -> MentorResult<ContextSummary> {
        let ghosts = self.list_ghosts(user_id)?;
        let summary_text = if ghosts.is_empty() {
            "当前暂无幽灵记忆，适合保持观察".into()
        } else {
            ghosts
                .iter()
                .take(2)
                .map(|ghost| format!("{}：{}", ghost.symbol, ghost.summary))
                .collect::<Vec<_>>()
                .join("；")
        };
        let summary = ContextSummary {
            user_id: user_id.clone(),
            summary: summary_text,
            evidence,
            generated_at: utc_now(),
        };
        let mut summaries = self
            .summaries
            .write()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;
        summaries.insert(user_id.0.clone(), summary.clone());
        Ok(summary)
    }

    pub fn latest_summary(&self, user_id: &UserId) -> MentorResult<Option<ContextSummary>> {
        let summaries = self
            .summaries
            .read()
            .map_err(|_| MentorError::Storage("memory lock poisoned".into()))?;
        Ok(summaries.get(&user_id.0).cloned())
    }
}

fn rank_by_pain(ghosts: &[GhostMemory], take: usize, ascending: bool) -> Vec<RankedTrait> {
    let mut sorted = ghosts.to_vec();
    sorted.sort_by(|a, b| {
        if ascending {
            a.pain_score.cmp(&b.pain_score)
        } else {
            b.pain_score.cmp(&a.pain_score)
        }
    });
    sorted
        .into_iter()
        .take(take)
        .map(|ghost| RankedTrait {
            name: ghost.symbol,
            score: ghost.pain_score,
        })
        .collect()
}

fn build_preferred_setups(ghosts: &[GhostMemory]) -> Vec<RankedTrait> {
    let mut counts: BTreeMap<String, Decimal> = BTreeMap::new();
    for ghost in ghosts {
        for token in ghost.summary.split_whitespace() {
            if token.chars().all(|c| c.is_ascii_uppercase()) && token.len() > 1 {
                *counts.entry(token.to_owned()).or_default() += Decimal::ONE;
            }
        }
    }

    counts
        .into_iter()
        .map(|(name, score)| RankedTrait { name, score })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentor_core::UserId;
    use rust_decimal_macros::dec;

    fn sample_ghost(user_id: &UserId, symbol: &str, summary: &str, pain: Decimal) -> GhostMemory {
        GhostMemory {
            memory_id: symbol.to_lowercase(),
            user_id: user_id.clone(),
            symbol: symbol.into(),
            summary: summary.into(),
            pain_score: pain,
            created_at: utc_now(),
        }
    }

    #[test]
    fn record_and_list_ghosts_per_user() {
        let service = MemoryService::new();
        let ghost = sample_ghost(&UserId("user-xyz".into()), "NVDA", "MA20 拉升", dec!(2));
        service.record_ghost(ghost.clone()).unwrap();
        let list = service.list_ghosts(&ghost.user_id).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].symbol, "NVDA");
    }

    #[test]
    fn synthesize_dna_produces_strengths_and_weaknesses() {
        let service = MemoryService::new();
        let user = UserId("dna-user".into());
        service
            .record_ghost(sample_ghost(&user, "AAPL", "MA20 试探", dec!(1)))
            .unwrap();
        service
            .record_ghost(sample_ghost(&user, "TSLA", "追高", dec!(4)))
            .unwrap();
        service
            .record_ghost(sample_ghost(&user, "NVDA", "破高", dec!(3)))
            .unwrap();
        let dna = service.synthesize_user_dna(&user).unwrap();
        assert!(dna.strengths.iter().any(|trait_| trait_.name == "AAPL"));
        assert!(dna.weaknesses.iter().any(|trait_| trait_.name == "TSLA"));
    }

    #[test]
    fn context_summary_hits_latest_ghosts_and_evidence() {
        let service = MemoryService::new();
        let ghost = sample_ghost(
            &UserId("user-summary".into()),
            "MSFT",
            "MA20 回踩 SETUP",
            dec!(2),
        );
        service.record_ghost(ghost.clone()).unwrap();
        let summary = service
            .create_context_summary(&ghost.user_id, vec!["pain noted".into()])
            .unwrap();
        assert!(summary.summary.contains("MSFT"));
        assert_eq!(summary.evidence, vec!["pain noted"]);
        let cached = service.latest_summary(&ghost.user_id).unwrap();
        assert_eq!(cached.unwrap().summary, summary.summary);
    }

    #[test]
    fn snapshot_round_trip_restores_ghosts_and_summaries() {
        let service = MemoryService::new();
        let user = UserId("snapshot".into());
        service
            .record_ghost(sample_ghost(&user, "NVDA", "MA20", dec!(3)))
            .unwrap();
        service
            .create_context_summary(&user, vec!["evidence".into()])
            .unwrap();

        let snapshot = service.export_snapshot().unwrap();
        let restored = MemoryService::new();
        assert!(restored.list_ghosts(&user).unwrap().is_empty());
        restored.restore_snapshot(snapshot).unwrap();
        assert_eq!(restored.list_ghosts(&user).unwrap().len(), 1);
        assert!(restored.latest_summary(&user).unwrap().is_some());
    }
}
