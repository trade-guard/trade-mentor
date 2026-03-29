# Trade Mentor

Trade Mentor 是一个全新的 Rust workspace，用来承载 TradeGuard 2.0 的“强教练模式”核心。

当前实现重点：

- `mentor-agent-runtime`：主 agent 会话、意图识别、任务步骤、主入口编排
- `mentor-market`：内存级实时行情缓存、订阅列表、指标/信号缓存
- `mentor-memory`：幽灵记忆、用户 DNA、上下文摘要
- `mentor-trade`：交易计划、持仓草稿、持仓提交、偏离事件、影子结果
- `mentor-coach`：行为事件、交易 episode、纪律画像、相似案例、反事实比较、干预策略
- `mentor-inbox`：挑战卡、提醒卡、扫描命中卡、no-trade 决策
- `mentor-web-api`：Axum 编排层，已经打通真实用户场景流

## Workspace 模块

- `mentor-core`：共享类型、错误、事件信封、身份与时间
- `mentor-agent-runtime`：主 agent 会话与多步骤编排
- `mentor-market`：行情、K 线、指标与派生信号
- `mentor-watch`：观察列表、观察意图、提醒规则
- `mentor-trade`：持仓草稿、持仓、计划、影子结果、偏离事件
- `mentor-memory`：用户 DNA、幽灵记忆、上下文摘要
- `mentor-skill`：skill 定义、编译结果、评测样例
- `mentor-coach`：教练引擎
- `mentor-inbox`：决策卡片与 no-trade 结果
- `mentor-web-api`：HTTP API
- `mentor-server`：本地服务启动器
- `agents/mentor-langgraph`：Python / LangGraph 主 agent 编排层

## API

- `GET /health`
- `GET|POST /api/state/snapshot`
- `POST /api/agent/sessions`
- `GET /api/agent/sessions/{user_id}/{session_id}`
- `POST /api/agent/messages`
- `POST /api/coach/events`
- `GET /api/coach/profile/{user_id}`
- `GET /api/coach/history/{user_id}`
- `POST /api/coach/similarity`
- `POST /api/coach/evaluate`
- `POST /api/coach/interventions/build`
- `POST /api/coach/interventions/{user_id}/{intervention_id}/status`
- `POST /api/watch/targets`
- `GET /api/watch/targets/{user_id}`
- `GET /api/watch/targets/{user_id}?include_market=true`
- `GET /api/watch/overview/{user_id}`
- `GET|PUT|DELETE /api/watch/targets/{user_id}/{watch_id}`
- `POST /api/watch/targets/{user_id}/{watch_id}/alerts`
- `DELETE /api/watch/targets/{user_id}/{watch_id}/alerts/{alert_id}`
- `POST /api/watch/triggers/evaluate`
- `POST /api/watch/triggers/auto-evaluate`
- `GET|POST /api/market/quotes`
- `GET /api/market/quotes/{symbol}`
- `POST /api/market/indicators`
- `POST /api/market/signals`
- `POST /api/market/subscriptions`
- `GET /api/market/subscriptions/{user_id}`
- `DELETE /api/market/subscriptions/{user_id}/{symbol}`
- `POST /api/memory/ghosts`
- `GET /api/memory/ghosts/{user_id}`
- `GET /api/memory/ghosts/{user_id}/{symbol}`
- `GET /api/memory/dna/{user_id}`
- `GET|POST /api/memory/context/{user_id}`
- `POST /api/trade/plans`
- `GET /api/trade/users/{user_id}/plans`
- `GET /api/trade/context/{user_id}/{symbol}`
- `PUT /api/trade/plans/{plan_id}`
- `POST /api/trade/plans/{plan_id}/cancel`
- `POST /api/trade/holdings/drafts`
- `POST /api/trade/holdings/drafts/{draft_id}/commit`
- `GET /api/trade/holdings/{user_id}`
- `POST /api/trade/deviations`
- `GET /api/trade/deviations/{user_id}`
- `POST /api/trade/shadow-outcomes`
- `GET /api/trade/shadow-outcomes/{user_id}`
- `POST /api/skills/drafts`
- `PUT /api/skills/drafts/{draft_id}`
- `POST /api/skills/drafts/{draft_id}/publish`
- `GET /api/skills/{user_id}`
- `GET /api/skills/definitions/{skill_id}`
- `GET /api/skills/{skill_id}/history`
- `POST /api/skills/{skill_id}/run`
- `POST /api/skills/{skill_id}/evaluate`
- `POST /api/skills/{skill_id}/scan`
- `GET /api/inbox/brief/{user_id}`
- `POST /api/flows/record-buy`
- `POST /api/flows/watch/ma20`
- `POST /api/flows/playbooks`

## 已打通的用户场景

- “我买了 NVDA，记录下来” → `POST /api/flows/record-buy`
- “NVDA 到 MA20 提醒我” → `POST /api/flows/watch/ma20`
- “我的自选股现在行情怎么样” → `GET /api/watch/overview/{user_id}` 或 `GET /api/watch/targets/{user_id}?include_market=true`
- “用缓存行情自动判断 NVDA 有没有碰到 MA20” → `POST /api/watch/triggers/auto-evaluate`
- “新建一个交易剧本：MACD / MA20 提醒我” → `POST /api/flows/playbooks`
- “扫描符合我这个剧本的票” → `POST /api/skills/{skill_id}/scan`
- “这个 symbol 我现在到底处于什么计划 / 偏离 / 影子状态” → `GET /api/trade/context/{user_id}/{symbol}`
- “我现在这个动作值不值得做” → `POST /api/coach/evaluate`，会自动补齐当前 `trade context` 并返回 `inbox`
- “直接和主 agent 对话，让系统自己路由 skill / 模块” → `POST /api/agent/messages`

## 运行

```bash
source "$HOME/.cargo/env"
cd /Users/xingdong/workspace/trade-mentor
cargo run -p mentor-server
```

服务默认监听 `127.0.0.1:8787`。

## LangGraph Runtime

LangGraph 主 agent 已单独放在：

- `/Users/xingdong/workspace/trade-mentor/agents/mentor-langgraph`

这个子项目负责：

- 主 agent 图状态
- `plan_then_act / direct_tools / react` 模式切换
- `main_coach / watch_scout / skill_planner / risk_officer / execution_clerk` 角色路由
- 通过 HTTP bridge 调用 Rust `mentor-server` 的真相源模块
