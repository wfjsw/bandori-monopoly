# 通用 Bot 计划：循环策略、任意人数与自对弈

状态：提案，2026-12-15。尚未实现；当前 `master` 的 Standard/Advanced/Chaos 和 ISMCTS 保持可用。

## 1. 目标与决策

### 目标

1. 一个共享模型处理任意人数 \(N\)，不固定四人，不在网络结构中写死座位数。
2. 不完美信息：每个座位只使用自己的公开视图、自己的手牌/抽牌堆组成和合法历史。
3. 动态动作：引擎生成合法候选，模型逐个给候选打分；动作数量不需要固定。
4. 自对弈学习：训练跨对局积累，而不是每次只重新搜索。
5. 支持多人非零和排名：不套用两人零和的 Nash 结论。
6. 保留现有启发式、ISMCTS 和 `deck_book` 作为基线、回退和可选增强。

### 核心决策

采用：

> **Recurrent Actor-Critic + PPO 最佳响应 + PSRO 风格策略群 + CTDE critic + 动态候选动作策略头。**

- 在线：只运行单座 Actor；可以不做搜索。
- 训练：PPO 学最佳响应；PSRO 风格策略群缓解循环；critic 可以读取完整 `World`。
- 搜索：第二阶段把同一策略/价值模型接入 ISMCTS 或 PUCT，按相同时间预算证明增益后再启用。
- 牌组：先冻结策略，再优化牌组；不要同时改变策略和牌组而无法归因。

### 非目标

- 不承诺多人 general-sum 下找到唯一或精确 Nash 均衡。
- 不先重写卡牌规则或训练一个 LLM。
- 不把 `legal_actions` 的搜索裁剪误认为完整合法动作集合。
- 不在第一版让网络从规则文字理解卡牌；先使用卡牌 ID 与结构化静态特征。
- 不因为引入模型而取消启发式回退。

## 2. 当前事实与约束

### 2.1 当前 Bot

- `SeatView` 是合法信息边界：`MatchState` + 自己手牌 + 自己排序抽牌堆 + 自己视图 extras，不读取对手 `World` 或手牌（`crates/bot-core/src/view.rs:21`）。
- 当前 ISMCTS 是单观察者、逐迭代确定化、启发式 rollout 和截断估值（`crates/bot-core/src/ismcts.rs:1`）。
- 当前估值以现金、土地、房屋为主（`crates/bot-core/src/eval.rs:1`）。
- 当前搜索动作是 `Action` 的子集，不是完整命令集合（`crates/bot-core/src/action.rs:44`）。
- 服务端和浏览器已有 `bot-service`/`bot-glue` 两条部署路径，超时或缺失可回退到启发式（`crates/bot-service/src/lib.rs:57`）。
- 原生训练可以使用 `rules-native`，但真实对局仍由沙箱规则权威执行；必须保留 native/sandbox drift 检查（`crates/rules-native/src/lib.rs:9`）。

### 2.2 人数不是单一常量

- 服务器建房限制为 ranked 2..6、casual 2..10（`crates/server/src/room.rs:795`）。
- `MatchMode` 规则范围为 Casual 3..10、Ranked 5..6（`crates/game-core/src/lib.rs:63`）。
- 直接 `Match::new` 会在构造时截断到 10 个座位，不能替代显式校验（`crates/game-core/src/engine/mod.rs:862`）。
- `cond-ir` 有 `MAX_PLAYERS = 4`，Kani 模型也主要覆盖 2..4（`crates/cond-ir/src/ctx.rs:85`、`crates/card-sdk/src/ctx.rs:539`）。这不是“服务器只支持四人”的证据，但说明 5..10 的规则覆盖需要实测。

**结论：**模型按无固定上限设计；生产首期支持当前合法范围。P0 必须实际跑 5..10 人，不能只根据类型推断兼容性。

### 2.3 当前动作接口不能原样用于训练

`crates/bot-core/src/action.rs` 的 `legal_actions` 是搜索子集：

- OPS 只返回出牌，不返回 `roll`；END 只返回 `Decline`。
- 缺少 `skill`、`redeem`、`discard`、部分 money/mulligan 和 setup 动作。
- 空表表示“委托给启发式”，不是“无决策”或“终局”。
- `estCost` 的 reserve 过滤是 Bot 策略，不是规则合法性。
- 拍卖、mortgage、multi 有搜索分支数裁剪。
- `Answer { index }`/`Pick { index }` 是 prompt 内相对下标，必须结合 prompt 内容编码，不能当全局动作 ID。

**必须先拆分：**

```text
legal_actions_full   = 规则允许的完整动作；不做 Bot 现金保留过滤，不折叠决策
legal_actions_search = 为 ISMCTS 预算裁剪的动作子集
```

setup 阶段第一版继续由现有引擎/deckbook 驱动；游戏内决策先覆盖完整动作。第二阶段再加入 `deck/ban/pick/preselect` 的学习动作。

## 3. 资料与选型结论

| 方法 | 能解决的问题 | 主要限制 | 本项目定位 |
|---|---|---|---|
| PPO | 通用 on-policy 策略改进，工程简单 | 自对弈不保证 Nash；多人非平稳；需要采样 | 内层最佳响应训练器 |
| R2D2 | 循环状态、存储隐藏状态、burn-in 处理历史 | 原论文是 value-based，不是多人均衡算法 | 历史编码/循环训练配方参考 |
| PSRO | 策略群、最佳响应、meta-strategy，支持一般 MARL | 对局矩阵和 oracle 成本高；多人只能近似 | 外层联赛与防循环 |
| NFSP | 最佳响应 + 平均策略，适合不完美信息 | 平均策略不是分布外安全保证；主要证据在两人扑克 | 可选平均策略头/稳定器 |
| CTDE | 训练时 critic 看全局，执行时 actor 看局部 | 不解决非平稳；critic 不能泄漏到线上 | 降低多人价值方差 |
| Deep CFR | 无需手工抽象的深度 CFR | 主要收敛结论是两人零和；需要遍历游戏 | 两人子游戏/长期对照 |
| ReBeL | 公共信念状态 + 搜索 + 学习 | 证明为两人零和；PBS 可能很大 | 长期搜索研究 |
| R-NaD/DeepNash | 无搜索、模型自由、自对弈收敛到近似均衡 | DeepNash 是两人零和；不能直接推广到多人 general-sum | 两人对照/正则化候选 |
| Deep Sets/Set Transformer | 可变大小集合、集合内交互 | 集合编码本身不解决座位顺序、均衡或动作 | 玩家/卡牌/动作编码器 |
| Invalid action masking | 在动态动作空间中正确采样和计算梯度 | 训练与推理必须一致；不解决策略质量 | 必备基础设施 |

**重要边界：**

- PPO 不是均衡求解器。
- PSRO 是策略群框架，不是“多人一定收敛”的证明。
- Deep CFR、ReBeL、R-NaD 的两人零和结论不能直接套到 N 人 general-sum。
- Deep Sets 的置换不变不等于座位可以任意交换；必须保留相对行动顺序。
- 搜索不是必需品；DeepNash 证明了无搜索自对弈路线在合适游戏中的可行性，但本项目仍需实测。

## 4. 总体架构

```mermaid
flowchart LR
    View[SeatView + 历史事件] --> Enc[玩家/卡牌/动作集合编码]
    Enc --> RNN[GRU 隐藏状态]
    RNN --> Actor[共享 Actor]
    Legal[legal_actions_full] --> Cand[候选动作编码]
    Cand --> Actor
    Actor --> Mask[Masked softmax / 报价分布]
    Mask --> Act[引擎执行]

    World[完整 World，仅训练] --> Critic[集中式 Critic]
    RNN --> Critic
    Critic --> Values[每座价值 V0..VN-1]

    League[策略群] --> PPO[PPO 最佳响应]
    PPO --> League
    League --> Meta[PSRO 元策略]
```

### 4.1 Actor 与 Critic 分离

- **Actor：**只读取 `SeatView` 和该座位历史，不读取 `World`。
- **Critic：**训练时读取完整 `World` 和公共状态；输出每个座位的价值。
- **部署：**只需要 Actor 和循环状态；Critic 不进入生产信息边界。
- **共享参数：**所有座位共享 Actor 权重，但每个座位有独立 GRU 状态。

### 4.2 变人数状态表示

输入由以下可变长 token 组成：

1. 全局 token：人数、模式、轮数、阶段、当前行动者、prompt 类型。
2. 每座 token：相对座位距离、角色/乐队、现金、地产、房屋、手牌数、出局状态等。
3. 自己手牌/抽牌堆组成：卡牌 token 多重集；抽牌堆不包含未知顺序。
4. 公共卡牌/地产 token：所有者、抵押、房屋、场地效果。
5. prompt token：选项、目标、价格、反击窗口和可用技能。

编码规则：

- 每座 token 带 `(seat - me) mod N`，避免把行动顺序丢掉。
- 使用 mask 处理变长集合；padding 不是语义上的“空玩家”。
- v1 先用共享 MLP + DeepSets pooling；若玩家间交互不足，再加一个轻量 Set Transformer/ISAB block。
- 卡牌使用 ID embedding + 静态结构化特征；不要把卡牌效果文字当成第一版必需输入。

### 4.3 动态候选动作表示

不采用固定的“每座几个输出槽”，而是：

```text
score_i = PolicyScore(actor_state, Encode(view, legal_action_i))
```

- 候选由引擎产生，模型只给合法候选打分。
- 对候选 logits 做 masked softmax，训练与推理使用同一候选集合。
- 拍卖使用离散报价候选；报价候选由当前价格、现金和估值生成，不在网络中写死人数。
- `Answer`/`Pick` 编码实际 prompt 选项、卡牌、目标、金额，而不是只编码下标。
- 保留完整动作与搜索子集两套接口，模型训练使用完整集合。

### 4.4 历史与 belief

每个座位维护一个 GRU 状态：

- 公开事件按事件类型、行动者、目标、卡牌、地产、金额等结构化字段编码。
- 自己私有事件只进入自己的 Actor。
- 每个座位独立更新，counteract 等非回合决策也更新历史。
- GRU 是近似 belief state，不宣称等同于 ReBeL 的公共信念状态。
- 重连或 worker 重启时，根据最近历史重建；历史不足则从零状态运行并记录质量标记。

## 5. 接口与实现分层

### 5.1 `bot-core`：纯数据与策略接口

建议新增，不把 ML 框架强加给现有搜索：

```text
Observation / HistoryEvent
ActionCandidate / ActionSet
PolicyDecision { action, log_prob?, priors, model_version }
PolicyModel {
    reset(seat, player_count)
    observe(history_event)
    decide(view, legal_actions_full)
    value(view_or_training_state) -> per-seat values
}
```

要求：

- `Observation`/`ActionCandidate` 带 schema version。
- `PolicyModel` 是 trait；heuristic、learned、search 使用不同实现。
- `bot-core` 继续目标无关，不依赖 PyTorch。
- `legal_actions_full` 的合法性只由引擎决定，不使用 `estCost` 过滤。

### 5.2 `game-core`：完整动作与训练入口

- 补齐 `Roll`、`Discard`、`Skill`、`Redeem`、money/mulligan 等动作。
- 保留 `Decline` 的现有兼容性，新增动作语义不要复用错误下标。
- 增加完整动作与 `NetMessage` 的稳定互转。
- 训练环境使用 `Match::new_seeded`，记录 `Seed256`、角色、牌组和模式。
- 提供按座位读取 `SeatView` 和训练专用完整 `World` 快照的接口。
- 生产命令仍由 `Match::act` 权威校验。

### 5.3 训练环境

建议用 Rust 原生引擎提供 Python 训练绑定，而不是在 Python 重写规则：

```text
reset(seed256, mode, personas, decks)
step(action) -> next decision / terminal
legal_actions_full(seat)
seat_view(seat)
critic_observation()       # 仅训练可用
terminal_rewards()         # 每座奖励
```

- 用 `rules-native` 提高吞吐；每个版本先跑 native/sandbox drift。
- Actor 进程只看到对应座位视图；critic 数据单独通道返回。
- 保存行为策略的 log-prob、候选动作和循环状态，保证 PPO 可重算。
- 离线环境不需要 `bot-glue`；浏览器 worker 只负责部署推理。

### 5.4 生产协议

当前 `decide(view, budget, seed)` 是无状态请求；GRU 需要增加会话状态：

- 会话键：`(room, match, seat, model_version)`。
- 增加 `reset`、`observe`、`decide`，或让 `decide` 携带上次确认后的事件增量。
- worker/service 保存每座 GRU 状态，并设置 LRU 过期与显式 reset。
- 只记录动作到 replay；模型内部状态不是对局权威状态。
- 模型不匹配、历史缺失、推理失败时回退到现有启发式。

## 6. 模型与奖励设计

### 6.1 第一版模型

- 小型共享 MLP + 集合 pooling + 128/256 维 GRU。
- 一个候选动作 scorer，一个集中式 Critic。
- 参数规模先小，保证 native 和 wasm 推理可接受；先测再增加层数。
- 可选辅助输出：动作先验、每个座位价值、牌组剩余分布；不要第一版同时加入太多任务。

### 6.2 价值与奖励

- Critic 输出 \(V_0,\ldots,V_{N-1}\)，而不是只输出“我减对手平均值”。
- 主奖励使用终局名次，沿用人数归一化效用：

\[
u_i = 2\frac{N-rank_i}{N-1}-1.
\]

- 结算分作为辅助指标，避免只学名次。
- 第一版优先使用终局奖励；若信用分配过难，再加**potential-based** shaping，避免手工现金 shaping 改变最优策略。
-  capped game 使用生产 `finish()` 和排名规则，不能另写一套训练结算。
- 记录破产、出局、退出、分数和名次，防止模型只优化现金。

### 6.3 合法动作掩码

- 在采样、log-prob、PPO ratio、梯度计算和推理全部使用相同掩码。
- 不用“非法动作惩罚”替代掩码。
- 单合法动作可直接跳过模型；空候选表是协议错误，不能静默当终局。
- 训练测试覆盖随机 N、随机 prompt、多人反击窗口和所有动作类型。

## 7. 训练流程

### 7.1 冷启动：行为克隆

1. 用现有 Standard 策略生成完整决策轨迹。
2. 对关键决策额外使用 Advanced/ISMCTS 生成教师标签。
3. 训练 Actor 预测动作，Critic 预测终局名次效用。
4. 保留拒绝动作和“委托启发式”的显式语义，不把空表样本丢掉。
5. 验证 policy-only 至少不明显弱于 Standard，再开始 RL。

行为克隆的目标只是解决冷启动，不是把教师当最优策略。

### 7.2 PPO 自对弈

- 每个座位共享模型，独立 GRU 状态。
- 学习者使用当前策略；对手从冻结策略群采样。
- 只用学习者自己的 on-policy 数据更新 PPO，避免旧对手数据被误当当前策略。
- 随机采样 N、模式、角色、座位、牌组和规则允许的对手。
- 训练集与评估集分开；固定随机种子并保存完整配置。
- 使用 recurrent rollout、存储初始 GRU 状态和 burn-in；R2D2 的循环状态处理作为参考。
- 每轮保存模型、特征 schema、动作 schema、规则哈希和训练种子。

### 7.3 策略群与 PSRO

策略池至少包含：

- 合法随机策略。
- 当前 Standard。
- 当前 Advanced/ISMCTS。
- 行为克隆模型。
- 最近若干 PPO checkpoint。
- 历史最佳模型。

每轮：

1. 从当前 meta-strategy 采样对手组合。
2. 用 PPO 训练近似最佳响应。
3. 加入策略池。
4. 用独立评估对局更新跨策略收益矩阵。
5. 更新 meta-strategy；N 人时按 N 分层估计，不让四人局支配所有元策略。

先用简单 league；当策略数和评估吞吐足够，再使用完整 PSRO/DCH，不要第一天就实现所有变体。

### 7.4 可选 NFSP/R-NaD

- 若 PPO 明显循环，加入 NFSP 式平均策略头作为稳定器。
- R-NaD 先在两人子游戏验证，不把两人结论直接写成多人保证。
- Deep CFR/ReBeL 只作为离线对照，不阻塞 PPO 主线。

## 8. 评估与统计验收

### 8.1 固定基线

必须同时保留：

1. 合法随机。
2. 当前 Standard。
3. 当前 Advanced/ISMCTS，固定预算和线程。
4. 行为克隆 policy-only。
5. PPO policy-only。
6. PPO + 可选搜索。

### 8.2 对局设计

- N=2..10 按模式合法范围分层；额外留出某些 N 做泛化测试。
- 同一候选使用相同 `Seed256`、角色组合、牌组和座位排列，使用公共随机数。
- 座位轮换，避免固定 seat 0 偏差。
- 同时评估：
  - 一座候选、其余为基线：测最佳响应。
  - 全部座位使用候选：测自对弈稳定性。
  - 对历史策略和未见过对手：测分布外鲁棒性。
- 不用单一 Elo 代替多人跨策略矩阵；多人存在非传递性。

### 8.3 指标

每个 N 单独报告：

- 胜率、平均名次、名次分布。
- 平均结算分、破产率、退出率。
- 拒绝动作数、空候选/回退次数。
- 决策延迟 p50/p95/p99、模型内存和吞吐。
- 训练稳定性、跨策略矩阵、策略群被利用程度。

### 8.4 接受门槛

- 训练集只用于训练，最终只相信留出种子/留出对手/留出角色组合。
- 使用配对差值和 bootstrap/正态近似置信区间；不比较两个独立均值就宣布胜利。
- 首轮至少 200 局做方向筛选；发布候选每个配置以约 1000 局为起点，直到主要差值 CI 足够窄。
- policy-only 在所有目标 N 上不能显著弱于 Standard；关键 N 上平均名次和结算分均不能退化。
- 只有“Policy + search”在相同时间预算下显著优于“Policy-only”，才开启搜索。
- 目标延迟由 P0 实测后锁定；不把旧文档中的毫秒数当当前测量结果。

## 9. 牌组优化计划

### 9.1 顺序

1. 先冻结一个策略 checkpoint 和规则哈希。
2. 用该策略作为牌组评估器，而不是一边训练策略一边改牌组。
3. 生成 `me` 级牌组；再按真实桌面分布做 `groups`/`seat_groups`。
4. 牌组更新后，必要时 fine-tune 模型，再重新验证牌组。

### 9.2 修复现有 `deckbook`

在 `crates/game-rules/examples/deckbook.rs` 上补：

- 独立 `--validation-seed`/留出集。
- 配对差值、CI 下界和最小样本量。
- 真正的回退父级：groups 对 me、seat_groups 对 groups、exact 对 seat_groups。
- 训练与评估使用 `new_seeded`。
- 覆盖多起点/双卡交换，避免单卡贪婪只得到局部最优。
- 虚构对局重建所有生效级别，不只回填 `book.me`。
- 每条输出保留候选来源、样本量、CI、种子、规则哈希和模型版本。
- `--out` 默认继续写 `target/scratch/deckbook`，验证后再写 `data/deck_book.json`。

### 9.3 牌组验收

- 候选必须完整合法，且 `deck::clean` 后为 10 张。
- 在独立种子、座位轮换和对手混合上胜过回退父级。
- 配对差值 CI 下界超过预设 margin，且名次不退化。
- 不能只凭 2、4、24 局的高方差结果发布。
- 牌书 header 除规则哈希外增加策略/模型版本；模型变化不应静默复用旧牌组。

### 9.4 预设与牌书分开

- 只改 Bot：发布 `data/deck_book.json`。
- 改所有玩家默认：再把验证过的 `me` 牌组回写 `personas.json` 的 `preset`。
- 两者不要混为一次变更，避免无法区分人类默认值与 Bot 策略的影响。

## 10. ISMCTS 的保留方式

1. 保留当前实现作为基线和回退。
2. 把 `PolicyModel` 的 priors 接到 `Simulator::action_priors`。
3. 把 Critic/价值模型接到截断估值；搜索时使用自己的座位价值。
4. 先测试 policy-only，再测试 policy + 少量搜索。
5. 搜索只用于拍卖、凑组、关键购买、关键反击等高价值决策。
6. 如果同预算搜索没有增益，生产只跑 Actor，避免“为了搜索而搜索”。

这使 ISMCTS 成为可插拔 policy improvement，而不是系统唯一核心。

## 11. 部署与回退

### 11.1 模型 artifact

每个模型包含：

- 权重与模型结构。
- 特征 schema、动作 schema。
- 规则集哈希、策略版本、模型版本。
- 训练人数范围、模式范围。
- 校验和与训练配置。

### 11.2 推理路径

- 服务端：`bot-service` 加载同一模型；新策略 ID 为 `neural`，不悄悄改变 `advanced` 的语义。
- 浏览器：`bot-glue` 加载同权重，保存每座 GRU 状态。
- 训练用 PyTorch；生产先用小模型推理 spike 选择 ONNX/纯 Rust 实现，不把 Python 依赖带入线上。
- 模型推理失败、超时、版本不匹配、历史缺失时回退到 Standard。
- 模型版本、规则哈希和动作 schema 不匹配时禁止作答，不允许静默使用旧模型。

### 11.3 灰度

1. 离线 shadow：模型只给建议，不改变对局。
2. 单机/托管：开启 `neural`。
3. 服务器单房间：小比例灰度。
4. 全量：按 N 和模式监控错误、回退、延迟与排名。
5. 保留一键切回 Standard/Advanced。

## 12. 实施阶段与交付

| 阶段 | 主要工作 | 交付 | 退出门槛 |
|---|---|---|---|
| P0 | 真实规则基准、人数/动作审计 | N=2..10 基准；完整动作清单；基线报告 | 合法动作无泄漏；真实规则可跑；所有 N 可测 |
| P1 | 完整动作与观测 schema | `legal_actions_full`、`ActionCandidate`、`SeatView` 训练序列 | 空表/非法动作/索引映射测试通过 |
| P2 | 训练环境 | native 环境、reset/step/view/critic/reward | 同 seed 可重放；native/sandbox drift 通过 |
| P3 | 行为克隆 | policy-only 模型、Python 训练与 Rust 推理 | 不明显弱于 Standard；推理结果一致 |
| P4 | PPO | 循环 Actor-Critic、集中式 Critic、单策略自对弈 | 留出集优于 BC/Standard；训练稳定 |
| P5 | 策略群 | league/PSRO、历史策略、跨策略矩阵 | 不明显循环；留出对手不退化 |
| P6 | 部署 | `neural` policy、会话 GRU、服务端/Worker 灰度 | 延迟、回退、模型版本和 replay 检查通过 |
| P7 | 神经搜索 | 先验/价值接入 ISMCTS | 同预算显著优于 policy-only，否则不开启 |
| P8 | 牌组优化 | 修复 deckbook、模型专属牌书 | 留出集显著胜过父级；发布可审计 |

### 建议顺序

- P0/P1/P2 先做完，否则 PPO 输入和动作语义不可靠。
- P3 是 P4 的冷启动，不要直接从零 RL。
- P4 先稳定，再做 P5；不要一开始同时实现 PPO、PSRO、NFSP、Deep CFR。
- P6 可在 P5 稳定后准备；P7 与 P8 独立，但 P8 必须冻结策略。
- P7 是可选，不是发布阻塞项。

### 工作量估算

以一名熟悉 Rust/Python 的工程师为假设，仅作规划估算：

- P0–P2：2–4 周。
- P3–P4：3–6 周。
- P5–P6：2–4 周。
- P7–P8：2–4 周，外加训练/牌组跑批时间。

实际时间取决于模拟器吞吐和规则回归，不把估算当测量。

## 13. 测试清单

### 动作与信息

- 所有 N、所有阶段、所有 prompt 的合法候选完整。
- `roll` 不会因空表被误当无决策。
- `skill`/`redeem`/`discard` 可学习且可执行。
- `estCost` 不再错误改变规则合法性。
- 两个只有隐藏状态不同、自己视图相同的世界，Actor 输入相同。
- Critic 的全状态信息不出现在 Actor 输入。

### 训练与重放

- 同一 `Seed256` 和配置可重放。
- 训练轨迹保存动作、log-prob、候选、历史状态和策略版本。
- native/sandbox drift 通过。
- 模型数值与 Python 导出在容忍误差内一致。
- 重置/重连后 GRU 状态可恢复或有明确降级。

### 生产

- 模型版本、规则哈希、schema 校验。
- 超时、空候选、非法动作、worker 崩溃都能回退。
- 每座 GRU 状态不串座、不串房间。
- replay 只依赖权威动作，模型内部状态不影响引擎一致性。

## 14. 风险与应对

| 风险 | 应对 |
|---|---|
| 实卡模拟太慢 | 先测 games/s；native、inline answers、并行环境；先做 policy-only |
| 稀疏终局奖励 | 行为克隆、集中式 Critic、potential-based shaping |
| 自对弈循环 | 历史策略群、PSRO、NFSP 平均策略 |
| 多人泛化假象 | 留出 N、留出角色、留出对手；每 N 单独报告 |
| 信息泄漏 | Actor 只读 SeatView；差分测试；Critic 仅训练 |
| 动作空间错误 | 完整候选、稳定编码、精确掩码、随机合法性测试 |
| 搜索无增益 | 保留 policy-only，按预算曲线启用 |
| 牌组与模型共同过拟合 | 冻结策略、独立验证、模型版本绑定牌书 |
| 模型版本漂移 | 模型/规则/schema 校验和、回退到 Standard |
| 把两人理论误套多人 | 文档明确“经验结果”与“已证明范围” |

## 15. 参考资料

### 核心算法

- PPO：<https://arxiv.org/abs/1707.06347>
- R2D2：<https://openreview.net/forum?id=r1lyTjAqYX>
- PSRO：<https://arxiv.org/abs/1711.00832>
- NFSP：<https://arxiv.org/abs/1603.01121>
- Deep CFR：<https://arxiv.org/abs/1811.00164>
- ReBeL：<https://arxiv.org/abs/2007.13544>
- R-NaD：<https://arxiv.org/abs/2002.08456>
- DeepNash：<https://arxiv.org/abs/2206.15378>
- PPO 实现实证：<https://arxiv.org/abs/2006.05990>

### 表示与多智能体

- Deep Sets：<https://arxiv.org/abs/1703.06114>
- Set Transformer：<https://arxiv.org/abs/1810.00825>
- MADDPG/CTDE：<https://arxiv.org/abs/1706.02275>
- COMA：<https://arxiv.org/abs/1705.08926>
- Invalid action masking：<https://arxiv.org/abs/2006.14171>

### 项目资料

- `docs/BOT.md`：当前 ISMCTS、deck book、策略书与测量。
- `docs/BOT-RESEARCH.md`：搜索加速、PIMC 限制、学习估值。
- `docs/REPLAY.md`：记录与回放。
- `crates/bot-core/src/action.rs`：当前动作抽象。
- `crates/bot-core/src/view.rs`：信息边界。
- `crates/game-rules/examples/deckbook.rs`：离线牌组生成器。

## 16. 首轮实现与实测（2026-12-15）

### 已完成的纵向切片

- `crates/bot-core/src/action.rs`：新增 `legal_actions_full`，补齐 `Roll`、`Discard`、`Skill`、`Redeem`、`Vote`、`Money`，并增加 `from_net_message`；保留 `legal_actions` 的 ISMCTS 搜索语义。
- `crates/bot-core/src/view.rs`：加入技能、可赎回和可抵押的公开合法性信息。
- `crates/bot-core/src/train.rs`：新增 `TrainingEnv`/`TrainingStep`/`TrainingDecision`，支持生产 `new_seeded`、逐步决策、完整候选、Critic 全状态和按座位终局奖励。
- `crates/bot-service/examples/strength.rs`：新增真实 native rules 的 2–10 人 Standard/Advanced 基准，支持 JSON 和种子配置。
- 新增 `bot-core/tests/action_full.rs`、`bot-core/tests/training_env.rs`、`bot-service/tests/training_env.rs`。

### 验证

- `cargo test -p bot-core`：45 passed，11 suites，1 ignored。
- `cargo test -p bot-service --test protocol --test training_env`：13 passed。
- `cargo test -p rules-native --test drift_quick`：1 passed。
- `cargo check -p bot-service --example strength`：通过。
- `cargo check -p bot-glue`：通过。
- `node tools/build-ruleset.mjs`：成功，291 张真实卡牌。

### 真实规则人数覆盖

命令：`strength --games 1 --max-rounds 1 --budget-ms 1 --policy <standard|advanced> --json`。每个 N 使用相同初始 seed；每个 N 一局、只跑一轮，**这是覆盖/延迟冒烟，不是强度显著性结论**。

| 人数 | Advanced 决策数 | Advanced 平均延迟 ms | Advanced 非法动作/服务错误/回退拒绝 |
|---:|---:|---:|---:|
| 2 | 9 | 1258.68 | 0 / 0 / 0 |
| 3 | 11 | 5.05 | 0 / 0 / 0 |
| 4 | 23 | 1600.63 | 0 / 0 / 0 |
| 5 | 18 | 3.59 | 0 / 0 / 0 |
| 6 | 26 | 9.18 | 0 / 0 / 0 |
| 7 | 30 | 668.58 | 0 / 0 / 0 |
| 8 | 45 | 735.43 | 0 / 0 / 0 |
| 9 | 81 | 729.32 | 0 / 0 / 0 |
| 10 | 68 | 1035.85 | 0 / 0 / 0 |

Standard 在 N=2..10 同样完成，平均决策延迟约 3.47–5.10 ms，非法动作/服务错误/回退拒绝均为 0。

### 下一阶段

- P3：使用 `TrainingEnv` 收集行为克隆轨迹，先训练 policy-only。
- P4：实现 PPO 与集中式 Critic；训练与评估分离。
- P5：将策略加入策略群，再决定是否使用 PSRO。
- P7：只有神经搜索同预算优于 policy-only 才启用。
- P8：在冻结策略后优化 `deckbook`。

## 17. P3 行为克隆实现（2026-12-15）

### 数据链路

- `Action` 增加 serde 序列化；`TrainingDecision`、`DecisionRecord`、`GameRecord` 可直接写 JSON。
- `crates/bot-service/examples/collect_bc.rs` 使用真实 native rules 和 `TrainingEnv`，Standard/Advanced 分别走 `act_request`/`decide_request`。
- 每个教师答案必须经 `from_net_message` 映射并匹配完整候选；没有候选索引时不强行选择第一个动作。
- 每行一个 `GameRecord`，保存整局决策、奖励、规则集、策略、错误和结束原因。
- `TrainingEnv::act` 在动作成功后执行 `tick(0.25)`，修复 queued END 导致同一决策无限重复的问题。

### 基线模型

- `tools/bot-rl/train_bc.py` 只依赖 Python 标准库。
- 使用全局/自己/对手摘要特征和逐候选动作特征，任意人数和候选数量共用一组线性权重。
- 训练/验证按整局划分，避免同一局决策泄漏。
- 这是 P3 的 policy-only 基线，不是最终 GRU/Set Transformer。

### 实测

- 数据：N=2/3/4/5，各 2 局，共 8 局、264 个决策。
- 所有 `errors=[]`，每个 `actionIndex` 都在合法候选范围内，每个奖励向量长度等于人数。
- 训练/验证：6/2 局。
- 训练准确率：0.7527；验证准确率：0.8718。
- 模型：`target/scratch/bot-bc/standard-model.json`，41 个有限权重。
- `python3 -m py_compile tools/bot-rl/train_bc.py`：通过。

下一阶段是 P4：将相同轨迹格式接入 PPO 和集中式 Critic，再把策略加入策略群。当前模型尚未接入线上 `bot-service`/`bot-glue`。

## 18. P4 PPO 与集中式 Critic（2026-12-15）

### 实现

- `DecisionRecord.critic` 保存训练专用完整 `World` 快照；Actor 仍只读 `SeatView`。
- `tools/bot-rl/train_ppo.py` 实现固定行为策略的 log-prob、PPO clipped ratio、按座位 GAE 和线性集中式 Critic。
- Critic 使用完整 `World.st` 与 `World.hidden`，按座位求值；隐藏手牌/牌堆只进入训练价值输入。
- 对手隐藏区域做聚合，保证不同人数使用同一特征维度。
- 行为策略来自 P3 的 Standard 行为克隆模型；这批数据用于 PPO 更新验证，下一步再增加真正的模型 on-policy 收集器。

### 实测

- 输入：8 局、264 个决策，所有记录都有 `critic.st` 和 `critic.hidden`。
- PPO：4 epochs，clipped ratio 0.2，GAE gamma 0.99、lambda 0.95。
- 训练准确率：0.7581；验证准确率：0.8718。
- 价值 MSE：0.2880。
- `valueVectorExample` 长度 5，对应五人局的每座价值。
- 模型：`target/scratch/bot-bc/ppo-model.json`。
- `tools/bot-rl/test_train.py`：N=2/3/4/6/10 的 Critic 维度和价值向量测试通过。

PPO 当前仍是离线小样本验证，尚未声称强度超过 Standard；下一步将 PPO policy 放回环境采样，并加入策略群。

## 19. On-policy 与策略群入口（2026-12-15）

### 共享模型推理

- `crates/bot-core/src/model.rs` 实现与 Python 一致的 41 维候选特征、Blake2b 卡特征、softmax、argmax 和采样。
- `LinearModel::load` 同时支持 BC `weights` 和 PPO `policyWeights`。
- `collect_bc --policy model --model PATH` 直接用模型采样，不再调用 Standard 教师。
- `DecisionRecord.behaviorLogProb` 保存真实行为概率，PPO 优先使用它。

### 新一轮 on-policy

- 输入：N=2/3/4/5，各 2 局，共 8 局、331 个决策。
- 所有记录 `policy=model`、`errors=[]`，每个候选索引有效，行为 log-prob 全部有限。
- 行为 log-prob 范围：-4.0778 到 -0.0049。
- 再训练 4 epochs 后验证准确率：0.5960；价值 MSE：0.2846。
- 模型：`target/scratch/bot-bc/ppo-onpolicy-model.json`。

### 策略群评估

- `strength` 增加 `--policy model --model PATH`，直接使用 `LinearModel` 和完整合法动作。
- `tools/bot-rl/league.py` 支持多 checkpoint、多人、同种子批量比较，输出胜率、名次、分数、非法动作、回退和延迟。
- 两个 checkpoint 在 N=2/3 各一局冒烟中均为 0 非法动作、0 服务错误、0 启发式回退；模型推理约 0.006–0.009 ms。
- 结果：`target/scratch/bot-bc/league.json`。一轮小样本只用于验证链路，不用于宣布强度胜负。

下一步：加入策略池采样和历史 checkpoint，再扩展循环网络；PSRO 目前使用 league 作为入口，不宣称已实现完整均衡求解。

## 20. 策略池迭代（2026-12-15）

### 混合策略采样

- `collect_bc --models a.json,b.json` 支持模型池。
- 每个决策使用 `(seat + game) % models.len()` 选择模型，记录 `DecisionRecord.modelIndex`。
- `GameRecord.models` 保存模型池顺序；行为 log-prob 与实际模型对应。
- 单模型 `--model` 与模型池 `--models` 向后兼容。

### 同模自对弈与候选对历史池

- `strength --policy model --model candidate.json`（或只有一个路径的 `--models`）让所有座位使用同一模型；`league.py --models new-a.json,new-b.json` 不带 `--opponents` 时，逐个候选独立进行这种同模自对弈。`summary` 仍是所有座位的汇总。
- `strength --policy model --models candidate.json,old-a.json,old-b.json` 使用候选对历史池。模型 0 是候选，占据 `game % players` 座位（局号从 0 开始）；其他座位在模型 1..N-1 中按局确定性轮换。
- `league.py --models new-a.json,new-b.json --opponents old-a.json,old-b.json` 会分别把每个候选放在模型池首位，即调用 `strength --models candidate,old-a,old-b`。这不会改变多候选原有的逐个评估方式。
- 每局和跨局的 `by_model` 都按 `model` 索引给出 `seats`、`mean_rank`、`win_rate`、`mean_score`，并用 `model_path` 保留索引到 checkpoint 的映射；跨局均值按座位数加权。只看候选强度时读取模型 0，不要直接混用包含对手座位的 `summary`。

### 历史 checkpoint 训练器

新增 `tools/bot-rl/league_train.py`：

- 每轮执行模型池采样、PPO、保存新 checkpoint、加入历史池。
- 池大小可配置，超出后淘汰最旧模型。
- `state.json` 记录 iteration、models 和 current，支持 `--resume`。
- 每轮可调用 `league.py` 评估整个池；`--skip-eval` 可只训练。

### 实测

- 完成 2 次完整迭代，第二次使用 `--resume`。
- 第 1 轮数据 30 个决策，第 2 轮数据 28 个决策。
- 第 2 轮两局均同时使用 `modelIndex=0/1`，所有错误为空。
- 池大小为 2，`state.json` 正确保留最近两个 checkpoint。
- 第一次评估的两个模型在 N=2/3 中均无非法动作、服务错误或启发式回退。

当前已实现策略池训练与评估闭环，尚未实现完整 PSRO 元求解器；下一步是扩大样本、引入按策略池的最佳响应评估，再替换线性编码为循环网络。

## 21. 最佳响应评估（2026-12-15）

### 候选对历史池

- `strength --models candidate,old1,old2` 支持模型池。
- 模型 0 是候选，候选座位按 `game % players` 轮换；其他座位使用历史模型。
- `by_model` 在每个对局及跨局输出模型、座位数、平均名次、胜率、平均分。
- `league.py --opponents old1,old2` 支持候选对历史池。
- `league_train.py --opponents pool` 支持当前池的最佳响应评估。

### 实测

- 两局两人中，候选与历史模型各获得 2 个座位。
- 候选 `ppo-model`：平均名次 1.5，胜率 0.5，平均分 9625。
- 历史 `ppo-onpolicy-model`：平均名次 1.5，胜率 0.5，平均分 9425。
- 两个模型非法动作、服务错误、启发式回退均为 0。
- 结果：`target/scratch/bot-bc/best-response.json`。

这次只是小样本链路验证；`by_model` 区分了“所有座位同模型”与“候选对历史池”，避免把平均名次 1.5 误读成强度相等。

## 22. 混合座位配对验收（2026-12-15）

### 配置

- 候选：`target/scratch/bot-league/iter-003/model.json`。
- 候选座位：`game % N`，其他座位使用 Standard 或 Advanced。
- 人数：N=2、3、4、6、10。
- 每 N 每基线 100 局，真实 native rules，`max_rounds=1`、`max_steps=10`、`budget_ms=1`。
- `rank_delta = candidate - baseline`，越低越好；`score_delta = candidate - baseline`，越高越好。
- 配对 CI 使用 `1.96 * sample_std / sqrt(n)`，结果保留 `games_detail`。

### 候选对 Standard

| N | n | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|---:|
| 2 | 100 | +0.060 ± 0.197 | -33.0 ± 93.5 |
| 3 | 100 | -0.105 ± 0.234 | +16.5 ± 73.3 |
| 4 | 100 | +0.040 ± 0.294 | -51.7 ± 85.4 |
| 6 | 100 | +0.168 ± 0.379 | -32.0 ± 49.5 |
| 10 | 100 | +0.111 ± 0.636 | -7.0 ± 58.3 |

### 候选对 Advanced

| N | n | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|---:|
| 2 | 100 | +0.060 ± 0.197 | -123.0 ± 158.7 |
| 3 | 100 | -0.105 ± 0.234 | +9.0 ± 77.0 |
| 4 | 100 | +0.040 ± 0.294 | -51.7 ± 85.4 |
| 6 | 100 | +0.144 ± 0.375 | -26.0 ± 49.7 |
| 10 | 100 | +0.111 ± 0.636 | -8.3 ± 58.4 |

### 验收结论

- 所有 rank/score CI 都跨 0，当前候选没有显著优于 Standard 或 Advanced。
- 不能再用 P3 的行为克隆准确率或几局 league 结果宣称 P3 强度门槛已通过。
- 当前 `iter-003` 接受状态：**未证明更强；保留为实验候选，不替换 Standard**。
- 工具：`strength --opponent-policy standard|advanced`、`league.py --opponent-policy`、`paired_ci.py`。
- 结果：`target/scratch/bot-eval/standard-n/`、`target/scratch/bot-eval/advanced-n/`。
- 这是短局/步数封顶验收，下一步在完整对局或更高步数上限下复测最佳候选。

交付工作树：`bot/general-plan`，路径 `/home/monopoly/bot-general-plan`。当前未提交；除六个 tracked-file 修改（含 `Cargo.lock`）外，其余文件均为 untracked。`rustfmt --check` 按修改文件运行，因为 `cargo fmt --all --check` 存在预存格式差异。

## 23. 第四、第五轮迭代验收（2026-12-15）

### 训练器改进

- `league_train.py` 新增 `--opponent-policy`、`--budget-ms`、`--max-steps`。
- `collect_bc` 同步支持 `--max-steps`。
- 评估前先保存 `state.json`，避免评估超时导致训练 checkpoint 丢失。

### 第四轮：对 Standard

`iter-004` 使用 500 局采样、4961 个决策，N=2/3/4/6/10 各 100 局配对评估。所有 CI 仍跨 0，但方向性改善：

| N | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|
| 2 | -0.020 ± 0.197 | +38.0 ± 85.2 |
| 3 | -0.045 ± 0.249 | +14.6 ± 86.0 |
| 4 | -0.187 ± 0.282 | +46.2 ± 68.3 |
| 6 | -0.060 ± 0.418 | +28.4 ± 68.7 |
| 10 | -0.178 ± 0.650 | +84.4 ± 81.0 |

### 第五轮：对 Advanced

`iter-005` 使用 500 局采样、4946 个决策，N=2/3/4/6/10 各 100 局配对评估：

| N | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|
| 2 | +0.080 ± 0.196 | -143.0 ± 156.1 |
| 3 | -0.105 ± 0.230 | +9.0 ± 71.7 |
| 4 | +0.067 ± 0.296 | -59.7 ± 87.3 |
| 6 | +0.144 ± 0.375 | -26.0 ± 49.7 |
| 10 | +0.111 ± 0.636 | -8.3 ± 58.4 |

### 结论

- `iter-004` 对 Standard 有方向性改善，但尚未显著。
- `iter-005` 对 Advanced 没有显著优势。
- 当前仍保留 Standard，未把新模型接受为生产替代。
- 这些是 `max_rounds=1`、`max_steps=10` 的短局验收；下一轮需要在完整对局上复测。
- 评估结果：`target/scratch/bot-league/iter-004/paired-ci.json`、`target/scratch/bot-league/iter-005/eval-*-ci.json`。

## 24. 完整对局复测（2026-12-15）

### 配置

- 候选：`iter-005/model.json`。
- N=2/3/4/6/10，各 20 局，`max_rounds=200`。
- Standard 组使用 `max_steps=100`；Advanced 组使用 `max_steps=20`。
- 真实 native rules，候选座位轮换，rank/score 配对 CI。

### 对 Standard

| N | n | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|---:|
| 2 | 19 | +0.158 ± 0.456 | -801.1 ± 1072.9 |
| 3 | 20 | +0.150 ± 0.518 | -403.5 ± 547.5 |
| 4 | 20 | +1.400 ± 0.353 | -1961.3 ± 841.1 |
| 6 | 20 | +0.480 ± 0.817 | -371.0 ± 309.7 |
| 10 | 20 | +1.056 ± 1.560 | -520.1 ± 432.5 |

### 对 Advanced

| N | n | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|---:|
| 2 | 20 | +0.200 ± 0.441 | -176.0 ± 141.4 |
| 3 | 20 | -0.300 ± 0.548 | +160.0 ± 222.7 |
| 4 | 20 | +0.667 ± 0.502 | -365.0 ± 384.8 |
| 6 | 20 | +0.000 ± 0.791 | -37.0 ± 162.6 |
| 10 | 20 | -0.333 ± 1.355 | -25.8 ± 172.6 |

### 结论

- N=4 对 Standard：rank +1.400 ± 0.353，score -1961 ± 841，候选显著更差。
- N=4 对 Advanced：rank +0.667 ± 0.502，候选也更差。
- 短局中的方向性改善不能直接外推到长对局。
- 当前 `iter-005` 仍不替换 Standard；下一轮先针对 N=4 的错误决策和估值做分析。
- 结果：`target/scratch/bot-full/standard-fast-ci.json`、`target/scratch/bot-full/advanced-fast-ci.json`。

## 25. 四人局动作分析：训练 sample、评估 argmax（2026-12-15）

### 证据

N=4、20 局、`iter-005`、Standard 基线、相同种子和候选座位：

- `argmax`：0 次 Play、0 次 Skill，平均手牌 1.876。
- `sample`：29 次 Play、5 次 Skill，平均手牌 0.881。
- game 16 中候选多次有 `playable=true`，但模型每次选择 Roll；Play 概率约 0.22–0.32，argmax 始终选 Roll。

### 配对结果

| 基线 | 决策方式 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---|---|---:|---:|
| Standard | argmax | +1.400 ± 0.353 | -1961.3 ± 841.1 |
| Standard | sample | +1.133 ± 0.577 | -1102.7 ± 537.1 |
| Advanced | argmax | +0.667 ± 0.502 | -365.0 ± 384.8 |
| Advanced | sample | +0.733 ± 0.482 | -235.0 ± 178.6 |

### 修正

- `strength --sample` 支持 `LinearModel::sample`。
- `league.py --sample` 和 `league_train.py --sample` 透传。
- `collect_bc --argmax` 保留确定性复现。
- 训练使用 sample 时，评估也优先使用 sample；argmax 作为单独对照，不再混称同一策略。

### 结论

主要行为问题是训练/评估决策方式不一致，导致 argmax 几乎从不出牌；但 N=4 的强度差不能仅归因于此。sample 改善了部分指标，差异尚未统计显著（n=20）；sample 对 Standard 仍显著更差，且对 Advanced 的 rank 从 +0.667 变为 +0.733。

- 分析数据：`target/scratch/bot-trace/standard-n4.jsonl`、`target/scratch/bot-trace/standard-sample-trace.jsonl`。
- 配对结果：`target/scratch/bot-full/standard-sample-ci.json`、`target/scratch/bot-full/advanced-sample-ci.json`。

## 26. 高步数训练：iter-006（2026-12-15）

### 训练配置

- N=4、20 局、Standard 对手、sample。
- `max_rounds=200`、`max_steps=10000`，避免只在 opening 训练。
- `league_train.py` 将 `--opponent-policy` 同时传给采样和评估。
- `analyze_trace.py` 增加 opening/midgame/late 和 `endReasons` 统计。

### 阶段覆盖

| 阶段 | 候选决策数 |
|---|---:|
| opening（round ≤ 5） | 480 |
| midgame（6–20） | 899 |
| late（>20） | 582 |

20 局全部 `endReasons=engine`，自然结束；不再只是 step-10 强制结算快照。全部候选决策共 1961 个，包含 Play、Skill、Mortgage、Redeem、Bid 等。

### 配对验收

`iter-006` 对 Standard，N=4、20 局、`max_steps=100`：

- `iter-005`：rank +1.133 ± 0.577，score -1102.7 ± 537.1。
- `iter-006`：rank +1.067 ± 0.572，score -1090.3 ± 536.5。

`iter-006` 有小幅改善，但 argmax/sample 差异仍未统计显著；它依然显著弱于 Standard。高步数训练是必要修正，但尚未达到替换 Standard 的门槛。

- 训练产物：`target/scratch/bot-league/iter-006/model.json`。
- 阶段统计：`target/scratch/bot-league/iter-006/trace-summary.json`。
- 配对结果：`target/scratch/bot-league/iter-006/eval-standard-ci.json`。

## 27. Autoresearch 第一轮：N=4 配对指标（2026-12-15）

### 固定基准

- 主指标：`rank_delta`，候选相对 Standard 的平均名次差，越低越好。
- 固定：真实 native rules、N=4、20 局、座位轮换、sample、seed=1、`max_rounds=200`、`max_steps=100`。
- 入口：主目录 `/home/monopoly/web/autoresearch.sh`，转发到实现工作树的 `autoresearch.sh`。
- 会话：`bot-n4-policy`，8 次实验后达到本轮上限。

### 实验结果

| Run | 变量 | rank Δ | score Δ | 决策 |
|---:|---|---:|---:|---|
| 13 | iter-006 基线 | 1.0667 | -1090.3 | keep |
| 14 | epochs=8 | 1.3333 | -1306.0 | discard |
| 15 | policy-lr=0.005 | 1.0667 | -1176.7 | discard |
| 16 | gamma=0.995 | 1.2000 | -1249.7 | discard |
| 17 | policy-lr=0.02 | 1.3333 | -1306.0 | discard |
| 18 | clip=0.1 | 1.0667 | -1176.7 | discard |
| 19 | gamma=0.98 | 1.2667 | -1296.7 | discard |
| 20 | lambda=0.90 | 1.2667 | -1296.7 | discard |

所有实验 `paired_games=20`。没有候选改善主指标；rank 持平的候选 score 变差，因此恢复 `iter-006` 作为当前最佳。CI 仍用于解释不确定性，不把小幅均值变化当显著提升。

### 最终复验

恢复最佳 checkpoint 后重新运行基准：

- `rank_delta=1.066666666667`
- `score_delta=-1090.333333333333`
- `paired_games=20`
- `rank_ci95=0.571924503258`
- `score_ci95=536.461213273959`

结论：本轮 autoresearch 没找到超过 `iter-006` 的超参数候选；下一轮应优先增加高步数训练样本或改特征/模型，而不是继续细调同一批数据的 PPO 超参数。

## 28. 留出种子与大样本 Standard 教师（2026-12-16）

### 基准修正

- `autoresearch.sh` 现在分别运行训练种子 `1` 和留出种子 `1001`，每集 20 局；主指标只看留出集。
- `iter-006`：训练 rank Δ=1.0667，留出 rank Δ=0.1333；留出 score Δ=-216.5，rank CI95=0.7194。说明此前单种子排序很容易受噪声影响。
- 当前恢复 `iter-006` 为 `target/scratch/autoresearch/current-model.json`。
- 主目录 `/home/monopoly/web/autoresearch.sh` 仍是 untracked wrapper；实现工作树为 `/home/monopoly/bot-general-plan`，没有 auto-commit。

### 教师数据

- N=4 100 局；N=2/3/6/10 各 25 局，共 200 局、20,000 决策。
- `max_rounds=200`、`max_steps=100`；全部记录为 `step_limit`，奖励是封顶状态排名，不冒充自然终局。
- `collect_bc --no-critic` 跳过 BC 不需要的 World 快照；精简数据约 64 MB。
- `train_bc.py` 按人数分层，每人数每 5 局留 1 局验证；160/40 局训练/验证。

### 大样本 BC 结果

- 训练/验证准确率：0.7501/0.7413；这只是模仿准确率，不是强度。
- 模型：`target/scratch/bot-bc/large/bc-model.json`。
- 留出 N=4：rank Δ=0.2000 ± 0.7410，score Δ=-360.8 ± 844.7；训练种子 rank Δ=1.3333 ± 0.4834。
- 与 `iter-006` 留出 rank Δ=0.1333 相比，大样本 BC 没有成为新冠军。

其他人数，留出种子 1001、每 N 20 局：

| N | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|
| 2 | +0.200 ± 0.441 | -1160.0 ± 1085.9 |
| 3 | +0.525 ± 0.441 | -918.0 ± 603.7 |
| 6 | +0.660 ± 0.878 | -443.3 ± 534.2 |
| 10 | +0.833 ± 1.430 | -138.9 ± 385.6 |

同配置 `iter-006` 对照：

| N | iter-006 rank Δ ± 95% CI | 大样本 BC rank Δ ± 95% CI |
|---:|---:|---:|
| 2 | +0.100 ± 0.447 | +0.200 ± 0.441 |
| 3 | +0.450 ± 0.482 | +0.525 ± 0.441 |
| 6 | +0.120 ± 0.877 | +0.660 ± 0.878 |
| 10 | +1.333 ± 1.549 | +0.833 ± 1.430 |

`iter-006` 在 N=2/3/6 更好，BC 在 N=10 的均值更好但 CI 很宽；恢复 `iter-006` 只针对当前 N=4 主基准，不代表全人数最优。结果：`target/scratch/bot-bc/large/iter006-other-n-ci.json`。

结论：仅扩大 Standard 教师数据仍未让线性 BC 达到 Standard；下一步先改特征/模型容量，再考虑 PPO。不要继续只调同一批数据的 epoch/lr。

- 教师数据：`target/scratch/bot-bc/large/teacher.jsonl`。
- N=4 结果：`target/scratch/autoresearch/bc-heldout.log`。
- 其他人数：`target/scratch/bot-bc/large/bc-other-n-ci.json`。

## 29. DAgger、Residual、MLP 与 Fallback（2026-12-16）

### 实现

- `collect_bc --teacher-policy standard|advanced`：在模型实际访问的状态上调用教师；保存 `teacherIndex`/`teacherAction`，不改变模型实际动作。
- 每条记录保存 `priors`，与线上 `action_priors` 使用同一启发式来源。
- `train_bc.py --residual`：学习 `log(prior) + linear_score`；`train_ranker.py` 提供相同特征的单隐层 MLP。
- `LinearModel` 支持 residual、MLP 和 `fallbackMargin`；`strength`/`collect_bc` 统一走 `choose`。
- fallback 在模型概率最高与次高差距不超过阈值时，选择 heuristic prior 最大的动作。

### 数据

- 第一轮：40 局、3,802 个模型访问状态，N=4 20 局，N=2/3/6/10 各 5 局；35 个正常记录、3,500 个决策用于训练。
- 异常：3 局教师 Mortgage 不在完整候选，2 局教师服务 `nothing for this seat to decide`；异常对局单独排除，没有静默替换标签。
- 第二轮：用第一轮 residual MLP 重新收集 40 局、4,000 个决策，全部 `step_limit` 且无教师异常；聚合后 75 局、7,500 个决策。

### N=4 留出种子 1001、20 局、Standard 对手、sample、max_steps=100

| 候选 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---|---:|---:|
| DAgger linear BC | +0.1333 ± 0.7194 | -304.2 ± 833.5 |
| DAgger residual linear | -0.2667 ± 0.7607 | +161.3 ± 788.9 |
| DAgger residual MLP | **-0.3333 ± 0.7312** | **+260.0 ± 757.4** |
| DAgger residual MLP + fallback 0.05 | -0.3333 ± 0.7312 | +178.0 ± 786.2 |
| 第二轮聚合 residual MLP | -0.2667 ± 0.7607 | +161.3 ± 788.9 |

第一轮 residual MLP 的均值最好，但所有 CI 跨 0；不能称为统计显著胜过 Standard。fallback 没改善 rank，score 均值略低。MLP hidden=8、epochs=6 没有超过 hidden=16/epochs=3 的第一轮均值。

- 训练产物：`target/scratch/bot-bc/dagger-*.json`。
- 统一评估：`target/scratch/autoresearch/experiments/`。
- 多人数复核：`dagger-mlp-n{2,3,6,10}-ci.json`。

最佳第一轮 residual MLP 在留出种子 1001、其他人数各 20 局的 rank Δ：N=2 **+0.200 ± 0.441**，N=3 **+0.225 ± 0.490**，N=6 **+0.540 ± 0.972**，N=10 **+0.222 ± 1.483**。因此 N=4 的均值改善尚未自动泛化到其他人数；当前 `current-model.json` 恢复为 `dagger-mlp.json`，仅作为 N=4 主基准最佳候选。

## 30. 百局显著性与架构搜索（2026-12-16）

显著性验收：N=4 留出种子 1001、100 局、Standard 对手、sample、`max_steps=100`，要求 rank Δ 的 95% CI 不跨 0。

| 候选 | rank Δ ± 95% CI | score Δ ± 95% CI |
|---|---:|---:|
| 41 维 residual MLP | +0.0400 ± 0.3096 | -338.8 ± 414.9 |
| 41 维 residual GBDT | -0.0533 ± 0.2790 | -53.1 ± 167.8 |
| 63 维 residual linear | +0.0667 ± 0.3116 | -340.4 ± 404.1 |
| 63 维 residual MLP | +0.0267 ± 0.3074 | -279.2 ± 387.3 |
| 63 维 residual GBDT | -0.0533 ± 0.2790 | -53.1 ± 167.8 |
| Advanced 教师 residual MLP | +0.1067 ± 0.2952 | -186.9 ± 363.3 |
| Advanced 教师 residual GBDT | -0.0133 ± 0.2841 | -76.2 ± 226.0 |
| AWR residual linear | +0.0267 ± 0.3096 | -282.3 ± 394.6 |

这些 100 局结果均未达到显著性；20 局 residual MLP 的 -0.333 不能直接外推。

- `model_search` 将 residual MLP 与 `MatchSim` heuristic prior 按 `modelWeight` 融合，保留原 ISMCTS 搜索。
- 资料：DAgger（Ross et al., 2011）；LambdaMART（Burges et al., 2010）；ReBeL（Brown et al., 2020）；AWR（Peng et al., 2019）。
- 混合搜索结果：`target/scratch/autoresearch/significance/search-{0.25,0.5,0.75}-100-ci.json`。

### 当前显著候选

`model_search` 使用 `dagger-mlp` 作为 residual MLP prior，`modelWeight=0.5`，`threads=2`，`budget_ms=1`，保留原 ISMCTS 搜索。N=4 留出种子 1001、100 局、Standard 对手：

- rank Δ=-0.200 ± 0.284，score Δ=-15.65 ± 340.74；100 局的 CI 仍跨 0，尚未显著。
- 200 局：rank Δ=-0.1467 ± 0.2019，CI 仍跨 0。
- **400 局**：rank Δ=-0.1567 ± 0.1437，score Δ=+160.89 ± 144.59，win-rate Δ=+0.0467 ± 0.0591；三项 95% CI 均不跨 0。
- 400 局由种子 1001 的 200 局、种子 2001 的 100 局、种子 3001 的 100 局组成，避免只用一批种子选噪声。
- 50 局单线程结果 rank Δ=-0.133 ± 0.373；20 局单线程 rank Δ=-0.400 ± 0.587，样本量会改变结论。

当前显著的是 `model_search` 混合策略，不是纯 MLP。显著性目前只在 N=4 的 400 局验收中成立。

多人数复核，同一模型、配置、留出种子 1001，每个 N 20 局：

| N | rank Δ ± 95% CI | score Δ ± 95% CI |
|---:|---:|---:|
| 2 | +0.300 ± 0.429 | -806.0 ± 939.4 |
| 3 | -0.075 ± 0.543 | -209.8 ± 863.3 |
| 6 | -0.420 ± 0.875 | +80.6 ± 371.7 |
| 10 | -0.056 ± 1.676 | +182.5 ± 483.2 |

只有 N=4 的 100 局结果达到显著；其他人数不能声称显著。

复现：`BOT_MODEL=target/scratch/bot-bc/dagger-mlp.json BOT_POLICY=model_search BOT_THREADS=2 BOT_MODEL_WEIGHT=0.5 BOT_GAMES=100 bash autoresearch.sh`。

### 模型贡献与多重比较控制

- 30ms、threads=2、2 局控制：`decisions=104`、`search_iterations=105`、`heuristic_decisions=82`、`search_fallbacks=0`，说明搜索确实完成，而不是全部启发式回退。
- 同种子、30ms、5 局，weight=0 与 weight=1 的决策数为 241/239，候选座位平均名次为 2.2/2.4；模型权重确实改变搜索结果。
- 400 局显著性使用 1001、2001、3001 三批种子，其中 2001/3001 在候选选择后追加，降低同一批种子多模型比较的风险。
- 100 局 rank Δ=-0.200 ± 0.284 的 CI 跨 0；不要把 100 局单独写成显著，最终显著结论来自 400 局。
