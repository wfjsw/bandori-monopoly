# 混合 Bot 实施与验收报告

## 交付范围

- 工作树：`/home/monopoly/bot-hybrid`
- 分支：`bot/hybrid-architecture`
- 继承此前未提交的 Bot/训练/评估工作，未合并到主分支。
- 详细计划：`docs/BOT-HYBRID-PLAN.md`。

## 已实现

### 执行器

- `bot-core/playbook.rs`：persona/wildcard、组合序列、卡牌/动作权重、乘法 prior。
- `data/playbooks.json`：户山香澄、千早爱音、弦卷心配置及通用兜底。
- `data/playbooks-conservative.json`：保守权重候选。
- `MatchSim`、直接模型、`bot-service`、`collect_bc` 共享执行器先验。
- `tools/bot-rl/optimize_playbooks.py`：同种子配对选择候选。

### 信念与高价值搜索

- `bot-core/belief.rs`：公开历史摘要、稳定 FNV-1a seed。
- `determinize_with_belief`：历史条件隐藏世界采样，保留原 `determinize` 兼容路径。
- 这是历史条件采样，不是完整 Bayesian 对手模型。
- `bot-service` 支持 `highValueOnly`：低价值节点模型直接选择/启发式兜底，高价值节点继续 ISMCTS。

### 分层策略

- `bot-core/hierarchy.rs`：动作类型、对象、参数、目标描述。
- 公共模型特征从 63 维扩展为 67 维；旧模型权重可继续加载。
- Python `train_bc.py` 与 Rust `model.rs` 同步特征编码。
- `model_search` 保留模型 + heuristic + 搜索混合。

### 训练与生产

- `collect_bc --playbook`：执行器教师轨迹。
- `bot-service` 支持 `playbook`、`model`、`modelWeight`、`highValueOnly`。
- `server` 支持 `BotServiceOptions` 和 `--bot-model`/`--bot-playbook`/`--bot-high-value-only` 等配置。
- 默认生产配置使用 `<data>/bot-models/hybrid-linear.json`、`<data>/playbooks.json`、高价值门控；`BM_BOT_*` 可覆盖。
- 未配置 `bot-service` 时，生产行为仍是原来的 Standard 路径。
- 采集：10 局四人真实规则，196 个决策；residual 模型训练/验证准确率 0.864/0.938。
- 模型：`data/bot-models/hybrid-linear.json`，来源为 `target/scratch/hybrid/round-001-linear.json`。

## 验收结果

### 配对指标

| 评估 | 样本 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---|---:|---:|---:|
| 混合模型，训练种子 | 10 | -0.133 ± 0.798 | +608 ± 1169 |
| 混合模型，留出种子 | 10 | +0.267 ± 0.958 | +626 ± 1117 |
| 无 playbook，留出种子 | 10 | +0.267 ± 0.958 | +626 ± 1117 |
| 当前/保守 playbook | 10 | +0.267 ± 0.958 | +626 ± 1117 |

- 当前与保守 playbook 结果相同，优化器按 rank/score 平局选择当前配置。
- 不能据此宣称 playbook 已提升强度或达到全局最优。
- 当前样本下没有显著性结论；CI 均跨 0。

### 多人数

每个 N 5 局、真实 native rules、Standard 对手、seed 9001、100 步封顶：

| N | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|
| 2 | -0.200 ± 0.960 | +596 ± 1311 |
| 3 | +0.000 ± 1.315 | +462 ± 2371 |
| 4 | -0.400 ± 0.978 | +593 ± 1462 |
| 6 | +0.120 ± 1.199 | -204 ± 628 |
| 10 | -2.556 ± 2.111 | +449 ± 880 |

- N=4 和 N=10 有方向性改善，但 CI 仍跨 0。
- 这些是短局/步数封顶结果，不能替代完整长局验收。

### 运行证据

训练种子四人混合搜索：453 个决策、90 次搜索、0 非法动作、0 服务错误、0 回退拒绝；全部以 `step_limit` 结束。该批次平均决策延迟约 284 ms，最大约 15.5 s，需继续做生产 SLA 评估。

## 验证命令

- `cargo test -p bot-core`：64 passed，12 suites，1 ignored。
- `cargo test -p bot-service --test protocol --test training_env`：13 passed。
- `cargo test -p server botsvc`：4 passed。
- `cargo check -p bot-service --examples`：通过。
- `python3 -m unittest tools/bot-rl/test_train.py`：4 passed。
- `python3 -m py_compile tools/bot-rl/*.py`：通过。
- `bash -n autoresearch.sh`：通过。

## 限制与下一步

1. 只有三个 persona 的专门 playbook，其他角色使用 wildcard；不是全 roster 完整牌组优化。
2. 信念目前是历史条件 seed，下一步应引入真正的公开事件条件分布。
3. 67 维手工/分层特征仍不是 GRU/attention 历史编码。
4. 训练数据量小，需扩大样本并使用新鲜留出种子。
5. 当前生产仍是可选混合策略，默认 Standard/Advanced 未替换。
6. 需要更长对局、更多人数和独立 seed 才能接受强度提升。

## 后续 autoresearch 显著性验收

### 最终候选

- 模型：`target/scratch/hybrid/round-001-linear.json`，40 局 DAgger、residual linear。
- 策略：`model_search`，`modelWeight=0.5`，30 ms，4 个搜索线程，`highValueOnly=true`，启用 `data/playbooks.json`，采样动作。
- 对手：Standard；真实 native rules；N=4；每局最多 200 轮、100 步封顶。
- 通过 `BOT_BUDGET_MS` 配置 autoresearch，旧脚本行为保持兼容。

### 显著提升证据

四个独立留出批次各 100 局，种子 1001、22001、23001、24001；合并 400 局后：

| 指标 | 候选减 Standard，均值 ± 95% CI |
|---|---:|
| rank Δ（越低越好） | **-0.250 ± 0.145** |
| score Δ（越高越好） | **+191.746 ± 149.871** |
| win rate Δ（越高越好） | **+0.0833 ± 0.0606** |

三个 CI 均不跨 0，达到本阶段“显著提升”门槛。结果文件：`target/scratch/hybrid/round-012-linear-100/heldout-400-ci.json`。

各批 rank Δ 分别为 -0.240、-0.040、-0.493、-0.227，仍有种子差异；不能将结果解释为所有局面都更强，也不能外推为无限步长完整对局结论。

### 模型权重与多人数复核

同种子 20 局对照：

- `modelWeight=0`：rank Δ=-0.200，score Δ=+221.0。
- `modelWeight=0.5`：rank Δ=-0.200，score Δ=+406.0。

输出不同，模型 prior 确实生效；该小样本只用于控制检查，不用于宣称显著提升。

N=2/3/6/10 各 20 局、种子 25001：

| N | rank Δ ± 95% CI |
|---:|---:|
| 2 | +0.000 ± 0.450 |
| 3 | +0.150 ± 0.518 |
| 6 | -0.840 ± 0.974 |
| 10 | +0.111 ± 1.133 |

N=6 有方向性改善，其他人数尚不显著；主要显著性结论目前仅适用于 N=4。

### 迭代记录

- 40 局扩大 DAgger：residual linear/MLP 验证准确率约 0.878/0.862。
- 直接模型、fallback、GBDT、旧 MLP、全节点搜索、1/30/100 ms 和多种权重均经过配对实验；大多数候选未显著。
- 400 局低成本/高预算实验有工具超时，已拆成独立批次，未把超时当作模型失败。
- 最终模型没有自动提交或合并到主分支；生产分支默认启用 `model_search` 混合配置。

## 生产接入与验收

### 生产配置

- 分支：`bot/hybrid-production`；工作树：`/home/monopoly/bot-production`。
- 最佳模型：`data/bot-models/hybrid-linear.json`，由 `round-001-linear.json` 部署。
- 默认 `model_search`：模型权重 0.5、`data/playbooks.json`、高价值门控。
- `BM_BOT_MODEL`、`BM_BOT_PLAYBOOK`、`BM_BOT_MODEL_WEIGHT`、`BM_BOT_HIGH_VALUE_ONLY` 可覆盖。
- 未配置 `bot-service` 时仍是原 Standard 路径；`bot-service` 请求失败仍走原有启发式回退。
- 生产请求测试：`crates/bot-service/tests/production_model.rs`。

### 长局验收

N=4、`model_search`、Standard 对手、真实 native rules、200 轮、1000 步封顶、30 ms 评估预算、4 搜索线程、采样动作。

| 批次 | 局数 | 平均轮数 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---|---:|---:|---:|---:|
| 种子 5001 | 5 | 30.6 | +0.933 ± 0.523 | -3660 ± 3979 |
| 种子 6001 | 5 | 29.0 | -0.933 ± 0.978 | +2618 ± 3795 |

- 10 局全部 `step_limit`，不是自然终局；种子方向相反，长局尚未显著。
- 两批均无非法动作、服务错误、回退拒绝；`search_fallbacks=0`。
- 初次双批次脚本超时 3600 秒，拆分留出批次后完成；超时是工具时间上限，不是模型错误。
- 结果：`target/scratch/production/long-1000/`。

### 多人数长局验收

N=2/3/4/6 各 5 局，N=10 3 局；同样 1000 步封顶、种子 8001。全部 `step_limit`，无非法动作、服务错误、回退拒绝。

| N | 局数 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|---:|
| 2 | 5 | +0.200 ± 0.960 | -2852 ± 8637 |
| 3 | 5 | -0.600 ± 1.176 | +5380 ± 7596 |
| 4 | 5 | -0.933 ± 1.280 | +3150 ± 3891 |
| 6 | 5 | -1.320 ± 1.411 | +4225 ± 3253 |
| 10 | 3 | -1.296 ± 4.416 | +2226 ± 4876 |

- N=3/4/6/10 的 rank 均值方向较好，但所有 CI 均跨 0；N=2 偏弱。
- 这些是小样本长局验收，不能替代此前 400 局 N=4 留出结果，也不能宣称所有人数显著提升。
- 结果：`target/scratch/production/multi-long/`。

### 验收脚本

- `BOT_MAX_STEPS` 已加入 `autoresearch.sh`，默认 100，可设 1000 复现长局。
- 生产请求测试、Bot core 64 项、Bot service 14 项、Server botsvc 4 项、Python 4 项均通过。
- 长局评估预算 30 ms；生产服务器的正常请求预算仍由 `server::botsvc` 控制，二者不要混淆。

### 免费时间与恢复时间

- 引擎 `bonus_time` 是免费时间，先消耗；`base_time` 是恢复时间，后消耗。
- 每次决策的恢复额度为 `min(剩余恢复时间 / 4, 1000 ms)`，不再把全部恢复余量开放给单次搜索。
- 搜索预算和外层请求超时都受 `免费余量 + 本次恢复额度` 限制；ponder 缓存命中不重复消耗搜索预算。
- Advanced bot/托管座位目前在引擎回合和提示 tick 中不直接扣减池；该额度是调度预算，不是引擎扣池规则。`prompt.time_left` 是软提示窗口，不是独立免费时间。
- 非当前座位的提示使用提示窗口，避免把当前回合座位的分池误归给应答座位。
- 服务响应返回实际 `free_ms`、`recovery_ms` 和有效 `budget_ms`，评估器复用相同上限。

## 生产路径修正与 Advanced 验收

### ponder 缓存

- `BotService::ponder` 现在与 `decide` 一样应用模型、playbook 和高价值门控。
- `bot-service::ponder` 与 `decide` 共用 `hybrid_options`，不再用纯 Advanced ponder 覆盖混合 decide。
- `BotService::in_process_with_options` 测试先 ponder 后 decide，断言 `reused=true`。

### 延迟与生产预算

`strength` 新增 `p95_decision_latency_ms`、`over_3s_decisions`、`slow_decisions`；`league.py` 同步透传。`over_3s_decisions` 是超过生产 3 秒上限的样本数，不是直接 `handle` 调用中的实际回退数；`strength` 自身没有 3 秒外层超时。

800 ms 预算、1000 步封顶、Advanced 对手、真实 native rules、种子 9001：

| N | 局数 | rank Δ ± 95% CI | score Δ ± 95% CI | p95 延迟 | >3 s/决策数 | 最大延迟 |
|---:|---:|---:|---:|---:|---:|---:|
| 2 | 2 | -1.000 ± 0.000 | +15580 ± 3606 | 9.776 s | 74/967 | 24.598 s |
| 3 | 2 | +0.000 ± 2.940 | +835 ± 15915 | 15.104 s | 92/872 | 44.461 s |
| 4 | 2 | +0.000 ± 3.920 | -2408 ± 11894 | 10.727 s | 70/887 | 19.713 s |
| 6 | 2 | -1.200 ± 1.176 | +783 ± 288 | 11.938 s | 50/898 | 45.440 s |
| 10 | 2 | +3.889 ± 0.000 | -4057 ± 299 | 11.271 s | 85/917 | 21.623 s |

- N=10 的候选明显偏弱；其他人数样本太小，不能宣称显著提升。
- N=4 最慢样本：seed `2923000000000000000000000000000000000000000000000000000000000000`、step 318、seat 0、6 个候选、19.713 秒。
- N=3 最慢样本：同 seed 前缀、step 524、seat 2、3 个候选、44.461 秒。
- 所有慢样本（seed、step、seat、候选数、耗时）保存在 `target/scratch/production/advanced-budget/*/games_detail[].slow_decisions`。
- N=4/N=10 初次并行批次超时 3600 秒，拆成各 2 局后完成；所有批次均无非法动作、服务错误、回退拒绝。
- **默认开启仍保留，但长局和生产预算 Advanced 对照尚未充分验证；不能把此前 N=4 对 Standard 的显著提升当成生产普遍强度保证。**

## 限时预算与扩大生产验收

### 实现

- `bot-service::budget_ms` 取请求预算、`deadline_ms - 100 ms` 和公开提示时钟剩余时间的较小值；没有运行中的提示时钟时不应用零时钟上限。
- `BotService::decide` 和 `ponder` 将请求超时写入 `deadline_ms`，因此生产与 in-process 路径都使用同一预算规则。
- `strength --timeout-ms` 模拟生产外层超时，超时后走启发式回退并记录 `service_timeouts`；`league.py` 同步传递参数和统计。
- 单次 ISMCTS 迭代仍可能超过预算；预算是搜索分配，不是硬取消。

### 生产预算配对

真实 native rules、`model_search` 对 Advanced、800 ms 搜索预算、3 秒外层超时、4 搜索线程、200 轮/1000 步封顶：

| N | 局数 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|---:|
| 2 | 3 | +0.333 ± 1.307 | +7126.667 ± 17071.324 |
| 3 | 3 | +1.500 ± 0.000 | -6571.667 ± 4344.494 |
| 4 | 8 | +0.500 ± 1.040 | -2806.250 ± 5057.675 |
| 6 | 3 | +1.800 ± 1.358 | -4849.333 ± 5236.904 |
| 10 | 3 | -1.296 ± 6.202 | +1915.926 ± 5788.758 |

N=3 的 rank Δ 为零宽 CI，呈小样本显著偏弱；其余人数的 CI 均跨 0（N=10 的单批 n=1 已合并为 n=3）。当前生产预算下没有足够证据证明候选优于 Advanced；N=2/3/4/6 的均值甚至偏弱，不能用此前 30 ms、Standard 对手的结果替代本次验收。

### 超时与结束原因

| N | 局数 | 决策数 | 实际超时 | 最大决策延迟 | 结束原因 |
|---:|---:|---:|---:|---:|---|
| 2 | 3 | 1301 | 124 | 3.412 s | 全部 step_limit |
| 3 | 3 | 1283 | 76 | 3.063 s | 全部 step_limit |
| 4 | 8 | 3630 | 488 | 3.716 s | 全部 step_limit |
| 6 | 3 | 889 | 118 | 3.224 s | 1 stuck、2 step_limit |
| 10 | 3 | 1483 | 172 | 3.962 s | 全部 step_limit |

这些是实际调用超时而触发的回退次数，不再只是 `over_3s_decisions` 估计。`strength` 的工作线程可能在调用方超时后继续完成，与生产服务的 in-flight 行为一致。结果文件：`target/scratch/production/budget-acceptance/summary.json`、`n4-single/combined-ci.json`、`multi/*-ci.json`。

### 验证

- `cargo test -p bot-service --test protocol --test production_model`：14 passed。
- `cargo test -p server botsvc`：5 passed。
- `cargo check -p bot-service --example strength`：通过。
- `python3 -m py_compile tools/bot-rl/league.py`、`bash -n autoresearch.sh`、`git diff --check`：通过。

## 真实 deadline 截止复验

### 修正内容

- 生产默认路径中，`deadline_ms` 和提示时钟通常只是冗余上限，因为服务端 `budget_ms` 已经先按提示限时计算；不能仅据此宣称模型“认识限时”。
- `MatchSim::with_deadline` 将搜索 deadline 传入 tree descent 和 rollout；到期返回当前 fork 的估值，不再让单次 rollout 跑满 4000 tick。
- `strength` 新增 `by_policy`，分别统计 `model_search` 与 `advanced` 的决策数、实际超时、p95 和最大延迟。
- 新增 `rollout_deadline_returns_horizon_with_current_value`，Bot core 回归增至 65 项通过。

### 配对结果

同样使用 800 ms 搜索预算、3 秒外层超时、4 搜索线程、200 轮/1000 步封顶；N=4 为 9 个唯一 Seed256，其他人数各 3 局：

| N | 局数 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|---:|
| 2 | 3 | +0.333 ± 1.307 | +4176.667 ± 12762.156 |
| 3 | 3 | +0.500 ± 1.960 | -4956.667 ± 6398.133 |
| 4 | 9 | -0.370 ± 1.047 | +174.815 ± 3985.906 |
| 6 | 3 | +0.600 ± 2.716 | -2322.000 ± 7812.749 |
| 10 | 3 | -0.185 ± 5.081 | +2010.000 ± 5985.909 |

所有 rank CI 均跨 0，生产预算下的强度提升仍未确认。N=4 的均值较好但样本量不足以宣称显著；N=6 仍有一局 `stuck`，其余为 `step_limit`。

### 分策略超时与延迟

| N | 候选决策/超时 | Advanced 决策/超时 | 候选 p95 | Advanced p95 |
|---:|---:|---:|---:|---:|
| 2 | 669 / 0 | 631 / 0 | 841 ms | 836 ms |
| 3 | 435 / 0 | 820 / 0 | 846 ms | 829 ms |
| 4 | 1001 / 0 | 3229 / 0 | 858 ms | 844 ms |
| 6 | 142 / 0 | 745 / 0 | 862 ms | 862 ms |
| 10 | 128 / 0 | 1266 / 0 | 855 ms | 854 ms |

- 这些批次全部实际超时为 0，证明当前超时率不是候选与 Advanced 混算造成的。
- 旧批次的 `p95≈3 s` 被 3 秒调用超时截断，不能直接与新批次的 0.8–0.9 s p95 比较；应优先比较实际超时率。
- 结果：`target/scratch/production/deadline-acceptance/summary.json`、`n4/combined-ci.json`、`multi/*-ci.json`。
- 当前默认生产配置仍未被证明在长局和所有人數上优于 Advanced；`deadline_ms` 预算上限本身不是强度证据。

## 免费与恢复时间生产验收

### 实际服务响应

`server/examples/clock_budget.rs` 使用真实 Casual `Match`、生产模型和
`BotService::in_process_with_options`，先 ponder 再 decide，并检查引擎池变化：

- 正常请求：实际 `free_ms=2000`、`recovery_ms=1000`、`budget_ms=800`，外层超时 2300ms。
- 低恢复余量：实际 `free_ms=0`、`recovery_ms=50`、`budget_ms=1`，外层超时 50ms。
- 两次 decide 均命中 ponder 缓存；`decide_fallback=0`，ponder 后不再重复搜索。
- `turn=-1` 的开局提示没有当前座位池，服务只使用软提示窗口；不能把它当成免费/恢复池。
- `BotAnswer` 现在透传 `budget_ms/free_ms/recovery_ms`，所以生产验收读取的是实际响应，而非重新计算预算。
- 结果文件：`target/scratch/production/clock-budget.json`。

### 实际引擎池行为

| 场景 | 初始 | 2.25s | 3.0s | 3.75s |
|---|---|---|---|---|
| bot 回合 | 2/30 | 2/30 | 2/30 | 2/30 |
| 人类/池计时回合 | 2/30 | 0.5/30 | 0/30 | 0/29.25 |

数值为 `bonus/base` 秒。当前 bot 回合 tick 不扣池；池变化也可能来自回合
refill，不能误记为扣减。人类/池计时座位先扣免费时间，再扣恢复时间。

`strength` 的 `by_policy.clock` 进一步记录生产长局中实际服务响应的
`budget/free/recovery` 均值、范围和样本数，并与 `service_timeouts` 分开统计。
`clock_budget` 和 `strength` 均通过 `TrainingEnv` 推进到真实回合，避免把
`turn=-1` 的开局提示误当成回合池。

### 长局实际时钟统计

N=4、种子 7001、200 轮/1000 步封顶、800ms 预算、3 秒超时，实际完成 31 轮：

| 策略 | 决策/响应 | 实际超时 | 预算均值 | 免费额度均值（范围） | 恢复额度均值（范围） |
|---|---:|---:|---:|---:|---:|
| `model_search` | 95/95 | 0 | 800ms | 28723.4ms（10000–30000） | 1000ms（1000–1000） |
| `advanced` | 290/290 | 0 | 800ms | 28178.6ms（10000–30000） | 1000ms（1000–1000） |

该局长局 `step_limit`，无非法动作、服务错误或回退拒绝。免费池范围是
bot refill/公开池的实际服务响应；`recovery_ms=1000` 是调度额度，不等于实际
消耗。结果：`target/scratch/production/clock-long/n4.json`。
