# Bandori Monopoly

BanG Dream 主题大富翁网页游戏。支持浏览器单人与人机对局、HTTP/SSE 联机房间、角色与卡牌规则、机器人、存档恢复和确定性回放。

## 功能

- 单人、多人房间、观战、选角和牌组；
- 卡牌、角色技能、事件、地块及标志物规则；
- 标准、混沌、进阶机器人及玩家托管；
- 本地存档、在线重连、`.bdrec` 记录和回放；
- 多规则 build、历史引擎归档和资料/牌组管理。

## 技术栈与架构

- **WebUI**：`webui/`，React、TypeScript、rsbuild；
- **共享引擎**：`crates/game-core`，Rust 2021，确定性比赛状态机；
- **规则**：`rules/`，独立 Rust guest workspace，经 `card-sdk` 的 host/guest ABI 编译为 WASM；
- **规则宿主**：`crates/game-rules`，服务端使用 wasmtime，浏览器使用 wasmi；
- **联机**：`crates/server`（axum/tokio）、`crates/rules-worker`，可选 Redis 共享状态；
- **浏览器桥**：`crates/web-glue`；进阶机器人另有 `crates/bot-service` 和 `crates/bot-glue`；
- **资料服务**：`crates/profile-server`，独立于游戏服务器。

```text
WebUI ──单机──> Web Worker ──> web-glue(WASM) ──> game-core + game-rules
  │
  └─联机──> HTTP/SSE ──> server ──> rules-worker / bot-service
                              └─> Redis（可选）与回放归档
```

单机的权威状态在浏览器，联机的权威状态在服务端；两者复用引擎与规则实现。

## 前置依赖

- Rust/Cargo，及 `wasm32-unknown-unknown` target；
- Node.js 24+、npm；前端已有锁文件时使用 `npm --prefix webui ci`；
- 与 `crates/web-glue/Cargo.toml` 精确版本一致的 `wasm-bindgen` CLI；
- 联机多进程部署可选 Redis；资料服务和进阶 bot 是独立可选项。

完整构建还会生成本地资产。部分 Live2D 工具、模型和图片/音频资源不随 Git 提交，按 `.gitignore` 与对应脚本准备；不要假定干净 clone 已带所有运行资产。

## 构建与运行

所有命令默认在仓库根目录执行。项目要求修改放在独立 worktree/task branch；详见 `AGENTS.md`。

### 规则与浏览器引擎

```bash
node tools/build-ruleset.mjs
node tools/build-glue.mjs
```

`build-ruleset.mjs` 生成 `dist/cards`、测试 fixtures、`webui/public/assets/rules` 和卡牌语言资源，并在末尾重建 bot glue。`build-glue.mjs` 生成 `webui/src/wasm/`；开发默认是 debug glue，生产使用 `NODE_ENV=production`。

### 单机和前端开发

```bash
npm --prefix webui run dev
```

`predev` 会生成 display 数据及 debug glue，rsbuild 监听 5173。单机可在浏览器 Worker 中运行；`webui/dist` 等已存在资产可支撑静态单机页面，但不等于联机后端。

### 联机开发

```bash
cargo run -p server --release -- --port 8080 --data data --static webui/dist
npm --prefix webui run dev
```

开发服务器默认将 `/api`、`/data`、`/builds` 代理到 `http://127.0.0.1:8080`，可用 `BM_API` 覆盖。若静态页面已生成，也可直接由游戏 server 的 `--static` 提供。协议、SSE、房间和资料服务见 [docs/SERVER.md](docs/SERVER.md) 与 [docs/PROFILE.md](docs/PROFILE.md)。

### 生产构建与部署

```bash
node tools/build-production.mjs
# 或从专用 deploy worktree 执行：
tools/deploy-production.sh
```

`build-production.mjs` 顺序构建规则、web glue、bot glue、前端，封存并校验引擎归档，再 release 构建 server、bot-service、rules-worker。`deploy-production.sh` 默认重置专用 deploy worktree 到本地 `master`，发布到 `bm-live`/`bm-webui`，停起 `monopoly.service` 并做健康检查；它不是只读命令，且不会自动 push master。详见 [docs/SERVER.md](docs/SERVER.md) 和 [docs/REPLAY.md](docs/REPLAY.md) 的部署章节。

## 测试与开发文档

### 卡牌开发

新增卡牌、规则 ABI、条件、i18n、目标测试和构建发布顺序见 **[docs/CARD-DEVELOPMENT.md](docs/CARD-DEVELOPMENT.md)**。规则细节参考 [docs/CARDS.md](docs/CARDS.md)、[docs/GUARDS.md](docs/GUARDS.md) 和 [docs/ENGINE.md](docs/ENGINE.md)。

### 常用轻量检查

```bash
npm --prefix webui run typecheck
npm --prefix webui run test:console
cargo test -p game-core
cargo test -p game-rules -p rules-cond -j 2
cargo test -p server -p profile-server
```

`cargo test --workspace --locked --offline -j 2` 覆盖更广，但在现有开发机上可能超过 20 分钟，不要作为每次小编辑的默认检查。Kani proofs 和 fuzz 为 opt-in，命令见 `AGENTS.md`。

### 文档导航

| 文档 | 内容 |
|---|---|
| [docs/CARD-DEVELOPMENT.md](docs/CARD-DEVELOPMENT.md) | 新卡牌/规则开发手册 |
| [docs/SERVER.md](docs/SERVER.md) | 联机协议、运行、测试和部署 |
| [docs/PROFILE.md](docs/PROFILE.md) | 资料服务、身份与上传 |
| [docs/ENGINE.md](docs/ENGINE.md) | 比赛状态机、规则桥与结算模型 |
| [docs/BOT.md](docs/BOT.md)、[docs/BOT-DRIVE.md](docs/BOT-DRIVE.md) | 机器人架构与驱动 |
| [docs/REPLAY.md](docs/REPLAY.md) | 回放格式、引擎身份和归档 |
| [docs/rulebook/](docs/rulebook/) | 规则书、覆盖与规则研究记录 |

`RECOVERY-CT.md` 是带时间点的恢复/工作记录，`docs/P0-FINDINGS.md` 是早期架构风险研究；其中命令、分支和测试状态不必然代表当前 HEAD。

## Credits

Ideas & Game mechanics: [@ileuxali](https://github.com/ileuxali), @这七深了, @Apulupie

Card & Character Design: @Apulupie, [@ileuxali](https://github.com/ileuxali), @这七深了,  [@hzsydy](https://github.com/hzsydy), @kexi, @ellaz, @0376

Game Mechanic Testers: @5+6=11, @Apulupie, [@ileuxali](https://github.com/ileuxali),  @这七深了, @dangzhili, @园田海未天下第一, @kexi, @user, @AcidicHCl, @八亿, [@hzsydy](https://github.com/hzsydy)

Tabletop Simulator Design: [@hzsydy](https://github.com/hzsydy), [@ileuxali](https://github.com/ileuxali)

Logic design: [@ileuxali](https://github.com/ileuxali)

All rights reserved unless explicitly stated.
