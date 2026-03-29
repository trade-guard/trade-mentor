use chrono::{DateTime, Duration, Utc};
use mentor_core::{InstrumentType, UserId};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IndicatorKind {
    Ma20,
    Macd,
    Rsi,
    VolumeSpike,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteSnapshot {
    pub symbol: String,
    pub instrument_type: InstrumentType,
    pub price: Decimal,
    pub quote_time: DateTime<Utc>,
    pub source: String,
    pub stale: bool,
    pub fallback_used: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kline {
    pub symbol: String,
    pub interval: String,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub volume: Decimal,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndicatorValue {
    pub symbol: String,
    pub timeframe: String,
    pub indicator: IndicatorKind,
    pub value: Decimal,
    pub as_of: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DerivedSignal {
    pub symbol: String,
    pub indicator: IndicatorKind,
    pub timeframe: String,
    pub summary: String,
    pub detected_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
struct QuoteRecord {
    snapshot: QuoteSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketStateSnapshot {
    pub quotes: Vec<QuoteSnapshot>,
    pub subscriptions: HashMap<UserId, Vec<String>>,
    pub indicators: HashMap<String, Vec<IndicatorValue>>,
    pub derived_signals: HashMap<String, Vec<DerivedSignal>>,
}

#[derive(Debug, Clone)]
pub struct QuoteCacheConfig {
    pub staleness_seconds: i64,
}

impl Default for QuoteCacheConfig {
    fn default() -> Self {
        Self {
            staleness_seconds: Duration::seconds(30).num_seconds(),
        }
    }
}

#[derive(Debug)]
pub struct QuoteCacheService {
    quotes: RwLock<HashMap<String, QuoteRecord>>,
    subscriptions: RwLock<HashMap<UserId, HashSet<String>>>,
    indicators: RwLock<HashMap<String, Vec<IndicatorValue>>>,
    derived_signals: RwLock<HashMap<String, Vec<DerivedSignal>>>,
    config: QuoteCacheConfig,
}

impl Default for QuoteCacheService {
    fn default() -> Self {
        Self::new(Default::default())
    }
}

impl QuoteCacheService {
    pub fn new(config: QuoteCacheConfig) -> Self {
        Self {
            quotes: RwLock::new(HashMap::new()),
            subscriptions: RwLock::new(HashMap::new()),
            indicators: RwLock::new(HashMap::new()),
            derived_signals: RwLock::new(HashMap::new()),
            config,
        }
    }

    pub fn upsert_quote(&self, mut snapshot: QuoteSnapshot) {
        let symbol = normalize_symbol(&snapshot.symbol);
        snapshot.stale = self.is_stale(snapshot.quote_time);
        let mut quotes = self.quotes.write().unwrap();
        quotes.insert(symbol, QuoteRecord { snapshot });
    }

    pub fn get_quote(&self, symbol: &str) -> Option<QuoteSnapshot> {
        let symbol = normalize_symbol(symbol);
        let quotes = self.quotes.read().unwrap();
        quotes.get(&symbol).map(|record| {
            let mut snapshot = record.snapshot.clone();
            snapshot.stale = self.is_stale(snapshot.quote_time);
            snapshot
        })
    }

    pub fn list_quotes(&self) -> Vec<QuoteSnapshot> {
        let quotes = self.quotes.read().unwrap();
        let mut rows = quotes
            .values()
            .map(|record| {
                let mut snapshot = record.snapshot.clone();
                snapshot.stale = self.is_stale(snapshot.quote_time);
                snapshot
            })
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| left.symbol.cmp(&right.symbol));
        rows
    }

    pub fn subscribe_symbol(&self, user_id: UserId, symbol: impl Into<String>) -> bool {
        let symbol = normalize_symbol(&symbol.into());
        let mut subscriptions = self.subscriptions.write().unwrap();
        let entry = subscriptions.entry(user_id).or_default();
        entry.insert(symbol)
    }

    pub fn unsubscribe_symbol(&self, user_id: &UserId, symbol: &str) -> bool {
        let symbol = normalize_symbol(symbol);
        let mut subscriptions = self.subscriptions.write().unwrap();
        if let Some(entry) = subscriptions.get_mut(user_id) {
            let removed = entry.remove(&symbol);
            if entry.is_empty() {
                subscriptions.remove(user_id);
            }
            removed
        } else {
            false
        }
    }

    pub fn subscriptions_for_user(&self, user_id: &UserId) -> Vec<String> {
        let subscriptions = self.subscriptions.read().unwrap();
        let mut symbols: Vec<String> = subscriptions
            .get(user_id)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        symbols.sort();
        symbols
    }

    pub fn list_subscribed_quotes(&self, user_id: &UserId) -> Vec<QuoteSnapshot> {
        self.subscriptions_for_user(user_id)
            .into_iter()
            .filter_map(|symbol| self.get_quote(&symbol))
            .collect()
    }

    pub fn store_indicator(&self, value: IndicatorValue) {
        let symbol = normalize_symbol(&value.symbol);
        let mut indicators = self.indicators.write().unwrap();
        let entry = indicators.entry(symbol).or_default();
        entry.push(value);
    }

    pub fn indicators_for(&self, symbol: &str) -> Vec<IndicatorValue> {
        let symbol = normalize_symbol(symbol);
        let indicators = self.indicators.read().unwrap();
        indicators.get(&symbol).cloned().unwrap_or_default()
    }

    pub fn latest_indicator_for(
        &self,
        symbol: &str,
        indicator: IndicatorKind,
        timeframe: Option<&str>,
    ) -> Option<IndicatorValue> {
        self.indicators_for(symbol)
            .into_iter()
            .filter(|item| {
                item.indicator == indicator
                    && timeframe
                        .map(|value| item.timeframe.eq_ignore_ascii_case(value))
                        .unwrap_or(true)
            })
            .max_by(|left, right| left.as_of.cmp(&right.as_of))
    }

    pub fn store_signal(&self, signal: DerivedSignal) {
        let symbol = normalize_symbol(&signal.symbol);
        let mut signals = self.derived_signals.write().unwrap();
        let entry = signals.entry(symbol).or_default();
        entry.push(signal);
    }

    pub fn signals_for(&self, symbol: &str) -> Vec<DerivedSignal> {
        let symbol = normalize_symbol(symbol);
        let signals = self.derived_signals.read().unwrap();
        signals.get(&symbol).cloned().unwrap_or_default()
    }

    pub fn latest_signal_for(
        &self,
        symbol: &str,
        indicator: IndicatorKind,
        timeframe: Option<&str>,
    ) -> Option<DerivedSignal> {
        self.signals_for(symbol)
            .into_iter()
            .filter(|item| {
                item.indicator == indicator
                    && timeframe
                        .map(|value| item.timeframe.eq_ignore_ascii_case(value))
                        .unwrap_or(true)
            })
            .max_by(|left, right| left.detected_at.cmp(&right.detected_at))
    }

    pub fn export_snapshot(&self) -> MarketStateSnapshot {
        let quotes = self.list_quotes();
        let subscriptions = self
            .subscriptions
            .read()
            .unwrap()
            .iter()
            .map(|(user_id, symbols)| {
                let mut symbols = symbols.iter().cloned().collect::<Vec<_>>();
                symbols.sort();
                (user_id.clone(), symbols)
            })
            .collect();
        let indicators = self.indicators.read().unwrap().clone();
        let derived_signals = self.derived_signals.read().unwrap().clone();

        MarketStateSnapshot {
            quotes,
            subscriptions,
            indicators,
            derived_signals,
        }
    }

    pub fn import_snapshot(&self, snapshot: MarketStateSnapshot) {
        let quotes = snapshot
            .quotes
            .into_iter()
            .map(|snapshot| {
                let symbol = normalize_symbol(&snapshot.symbol);
                (symbol, QuoteRecord { snapshot })
            })
            .collect::<HashMap<_, _>>();
        let subscriptions = snapshot
            .subscriptions
            .into_iter()
            .map(|(user_id, symbols)| {
                (
                    user_id,
                    symbols
                        .into_iter()
                        .map(|symbol| normalize_symbol(&symbol))
                        .collect::<HashSet<_>>(),
                )
            })
            .collect::<HashMap<_, _>>();

        *self.quotes.write().unwrap() = quotes;
        *self.subscriptions.write().unwrap() = subscriptions;
        *self.indicators.write().unwrap() = snapshot.indicators;
        *self.derived_signals.write().unwrap() = snapshot.derived_signals;
    }

    fn is_stale(&self, quote_time: DateTime<Utc>) -> bool {
        Utc::now().signed_duration_since(quote_time).num_seconds() > self.config.staleness_seconds
    }
}

fn normalize_symbol(input: &str) -> String {
    input.trim().to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn sample_snapshot(symbol: &str, age: Duration) -> QuoteSnapshot {
        QuoteSnapshot {
            symbol: symbol.to_owned(),
            instrument_type: InstrumentType::Stock,
            price: Decimal::new(100, 2),
            quote_time: Utc::now() - age,
            source: "test".to_owned(),
            stale: false,
            fallback_used: false,
        }
    }

    #[test]
    fn round_trip_quote_updates_and_staleness() {
        let cache = QuoteCacheService::default();
        cache.upsert_quote(sample_snapshot("aapl", Duration::seconds(0)));
        let fresh = cache.get_quote("AAPL").unwrap();
        assert!(!fresh.stale);

        cache.upsert_quote(sample_snapshot("aapl", Duration::seconds(120)));
        let stale = cache.get_quote("aapl").unwrap();
        assert!(stale.stale);
    }

    #[test]
    fn subscriptions_register_and_cleanup() {
        let cache = QuoteCacheService::default();
        let user = UserId("u1".into());
        assert!(cache.subscribe_symbol(user.clone(), "nvda"));
        assert!(cache.subscribe_symbol(user.clone(), "goog"));
        assert_eq!(2, cache.subscriptions_for_user(&user).len());

        assert!(cache.unsubscribe_symbol(&user, "nvda"));
        assert_eq!(1, cache.subscriptions_for_user(&user).len());
        assert!(cache.unsubscribe_symbol(&user, "goog"));
        assert!(cache.subscriptions_for_user(&user).is_empty());
    }

    #[test]
    fn indicator_and_signal_persistence() {
        let cache = QuoteCacheService::default();
        let indicator = IndicatorValue {
            symbol: "tsla".into(),
            timeframe: "1D".into(),
            indicator: IndicatorKind::Ma20,
            value: Decimal::new(1, 0),
            as_of: Utc::now(),
        };
        cache.store_indicator(indicator.clone());
        assert_eq!(1, cache.indicators_for("TSLA").len());

        let signal = DerivedSignal {
            symbol: "tsla".into(),
            indicator: IndicatorKind::Macd,
            timeframe: "1D".into(),
            summary: "macd golden".into(),
            detected_at: Utc::now(),
        };
        cache.store_signal(signal.clone());
        assert_eq!(1, cache.signals_for("tsla").len());
    }

    #[test]
    fn market_snapshot_round_trip_restores_state() {
        let cache = QuoteCacheService::default();
        let user = UserId("u9".into());
        cache.upsert_quote(sample_snapshot("nvda", Duration::seconds(0)));
        cache.subscribe_symbol(user.clone(), "nvda");
        cache.store_indicator(IndicatorValue {
            symbol: "NVDA".into(),
            timeframe: "1d".into(),
            indicator: IndicatorKind::Ma20,
            value: Decimal::ONE,
            as_of: Utc::now(),
        });

        let snapshot = cache.export_snapshot();
        let restored = QuoteCacheService::default();
        restored.import_snapshot(snapshot);

        assert!(restored.get_quote("NVDA").is_some());
        assert_eq!(
            restored.subscriptions_for_user(&user),
            vec!["NVDA".to_owned()]
        );
        assert_eq!(restored.indicators_for("NVDA").len(), 1);
    }
}
