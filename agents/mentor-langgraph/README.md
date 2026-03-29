# Trade Mentor LangGraph Runtime

这个子项目补上了 Trade Mentor 2.0 里缺失的 Python / LangGraph 编排层。

## 目标

- 让主 agent 运行在 LangGraph 上，而不是把编排逻辑硬编码在 Rust 里
- 保持 `market / watch / trade / memory / coach / skill` 这些 Rust 模块继续持有真相源
- 让 LangGraph 只负责：
  - supervisor 路由
  - 模式切换（`plan_then_act` / `direct_tools` / `react`）
  - 角色路由（`main_coach` / `market_researcher` / `watch_scout` / `skill_planner` / `risk_officer` / `execution_clerk`）
  - tool 调用链编排
  - 多意图串行拆分与结果汇总

这个项目不保留旧的根级兼容 shim；正式入口统一收敛到 `runtime/`。

## 架构

- `supervisor/`：路由规则、prompt、planner、structured output model
- `agents/`：六个 specialist 的独立 policy / executor 包，以及通用 specialist subgraph runtime
- `skills/`：skill descriptor / selection registry，把 intent 映射到可执行 playbook / coach skill
- `tools/`：Rust API tool descriptor 与 runtime bridge
- `memory/`：轻量 working memory / scratchpad / evidence helper
- `runtime/`：真实 graph / CLI / service / streaming / LangGraph app 入口
- `agents/context.py`：按意图预取 `coach / memory / market` 只读上下文，增强风险评估、扫描、简报

当前 specialist roster：

- `execution_clerk`
- `watch_scout`
- `skill_planner`
- `market_researcher`
- `risk_officer`
- `main_coach`

每个 specialist 都是独立子图：`specialist planner -> backend tool execution`。
图装配现在由 `agents/registry.py` 驱动；新增 specialist 时，不需要再去 `runtime/graph.py` 手写一组 wrapper。

当前已经补上的功能增强：

- `risk_officer` 在正式评估前会预取：纪律画像、相似案例、用户 DNA、上下文摘要、缓存 quote、watch targets
- `market_researcher` 在扫描前会预取：用户 DNA、上下文摘要、watch targets、skill evaluation、skill run history
- `main_coach` 在生成简报前会预取：纪律画像、用户 DNA、上下文摘要、watch targets
- `skill_planner` 在发布剧本后会自动拉取 skill evaluation；如果提供 `run_input`，还会做一次 preview run
- supervisor 现在支持多意图串行请求，例如“先新建剧本，然后扫描”

## 目录

- `src/trade_mentor_langgraph/supervisor/`：supervisor planner / routing / prompt / models
- `src/trade_mentor_langgraph/agents/`：subagent policy packages 与 specialist runtime
- `src/trade_mentor_langgraph/skills/`：skill registry / selection
- `src/trade_mentor_langgraph/tools/`：tool registry / backend dispatch
- `src/trade_mentor_langgraph/memory/`：scratchpad / evidence helper
- `src/trade_mentor_langgraph/runtime/`：graph / CLI / service / streaming / app 等运行时实现
- `tests/test_graph.py`：图路由、服务与 registry 测试

正式入口：

- `trade_mentor_langgraph.runtime.graph`
- `trade_mentor_langgraph.runtime.cli`
- `trade_mentor_langgraph.runtime.service`
- `trade_mentor_langgraph.runtime.streaming`
- `trade_mentor_langgraph.runtime.app`

当前支持的编排模式补充：

- 单意图：直接路由到对应 specialist
- 多意图：将一句话拆成多个可执行 task，按顺序串行执行，并汇总回复

## Quick Start

先启动 Rust 真相源：

```bash
source "$HOME/.cargo/env"
cd /Users/xingdong/workspace/trade-mentor
cargo run -p mentor-server
```

## 运行

```bash
cd /Users/xingdong/workspace/trade-mentor/agents/mentor-langgraph
uv venv --python 3.11 .venv
source .venv/bin/activate
uv pip install -e ".[dev]"
mentor-langgraph "新建一个交易剧本：MACD 金叉提醒我" --user-id demo-user
```

流式调试：

```bash
mentor-langgraph "扫描一下符合我这个剧本的票" --user-id demo-user --stream
```

带上下文运行：

```bash
mentor-langgraph \
  "我买了 NVDA 记录下来" \
  --user-id demo-user \
  --context '{"quantity":"10","entry_price":"600"}'
```

## LangGraph CLI

```bash
cd /Users/xingdong/workspace/trade-mentor/agents/mentor-langgraph
langgraph dev
```

默认会连接 `http://127.0.0.1:8787` 上的 Rust `mentor-server`。

独立 HTTP / SSE 服务：

```bash
mentor-langgraph-serve --host 127.0.0.1 --port 8090
```

可用端点：

- `GET /health`
- `POST /invoke`
- `POST /stream` (`text/event-stream`)

`/invoke` 示例：

```bash
curl -X POST http://127.0.0.1:8090/invoke \
  -H 'content-type: application/json' \
  -d '{
    "user_id":"demo-user",
    "message":"新建一个交易剧本：MACD 金叉提醒我，然后扫描符合我这个剧本的票",
    "mode":"plan_then_act",
    "context":{}
  }'
```

`/stream` 示例：

```bash
curl -N -X POST http://127.0.0.1:8090/stream \
  -H 'content-type: application/json' \
  -d '{
    "user_id":"demo-user",
    "message":"我准备追 NVDA，不设止损，这个值不值得",
    "mode":"plan_then_act",
    "context":{"entry_price":"620","override_count":2}
  }'
```

## 错误契约

- `/invoke` 对无效 JSON、字段缺失、运行失败返回结构化 `{"error": ...}` JSON
- `/stream` 对请求校验失败直接返回 JSON 错误；运行期失败通过 SSE `event: error` 发出结构化错误
- SSE 错误体包含 `code / message / type / stage`

## 测试

运行单元测试：

```bash
cd /Users/xingdong/workspace/trade-mentor/agents/mentor-langgraph
.venv/bin/pytest -q
```

当前测试覆盖：

- graph 路由与多意图串行执行
- specialist 上下文预取
- service `/health`、`/invoke`、`/stream`
- 流式错误事件与结构化错误返回
- runtime/root exports 与 registry 元数据

## OpenAI 配置

如果你要启用真实 LLM supervisor / specialist planner：

```bash
export OPENAI_API_KEY=...
export MENTOR_LANGGRAPH_OPENAI_SUPERVISOR_MODEL=gpt-5-mini
export MENTOR_LANGGRAPH_OPENAI_SPECIALIST_MODEL=gpt-5-mini
```

如果没配 key，系统会自动降级到 deterministic planner，但图结构和 specialist subgraph 仍然可运行。
