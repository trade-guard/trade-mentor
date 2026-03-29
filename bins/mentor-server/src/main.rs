use std::net::SocketAddr;
use std::sync::Arc;

use mentor_agent_runtime::AgentRuntimeService;
use mentor_coach::CoachEngine;
use mentor_inbox::InboxService;
use mentor_market::QuoteCacheService;
use mentor_memory::MemoryService;
use mentor_skill::SkillService;
use mentor_trade::TradeService;
use mentor_watch::WatchService;
use mentor_web_api::build_app;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_target(false)
        .compact()
        .init();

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
    let app = build_app(
        agent_runtime,
        coach,
        watch,
        skill,
        market,
        memory,
        trade,
        inbox,
    );
    let address = SocketAddr::from(([127, 0, 0, 1], 8787));
    let listener = tokio::net::TcpListener::bind(address).await?;

    info!("trade-mentor listening on http://{}", address);
    axum::serve(listener, app).await?;
    Ok(())
}
