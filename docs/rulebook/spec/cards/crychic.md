# CRYCHIC -- cards, character skills, band skill

Unit `c-crychic`. Owns `rules/tests/tests/spec_card_crychic.rs` and this file.

Sources, in precedence order (see `docs/rulebook/spec/README.md`):

1. Live sheet: `docs/rulebook/cards.json` (15 `CRYCHIC:` entries),
   `data/characters.json` (5 characters with `band == "CRYCHIC"`),
   `data/bands.json` (`name == "CRYCHIC"`).
2. `docs/rulebook/rulebook-doc.md` for global vocabulary ([手] / [反击] /
   [持续] / [特] / [停留] / [晕眩] / [传送] / [触发结算] / [奇迹水晶]).
3. TEST-FINDINGS §6 rulings unless newer sheet text supersedes them.

Upstream text source for this synchronization:
`/home/monopoly/bangdream-monopoly/Docs/CharacterAndCardLibrary/CRYCHIC.md`
(origin/main `767a181f`). Quotes below follow that file; implementation
observations remain local.

`rulebook.txt` is **not** authoritative. A discrepancy is a plain failing
test. Clauses that cannot be tested yet get a doc entry saying why.

Clause IDs: `C-CRYCHIC-<slug>-<n>`.

---

## CRYCHIC:一起演奏音乐的命运共同体 (`destiny`)

**Source:** `cards.json#CRYCHIC:一起演奏音乐的命运共同体`

**Quote:**

> 一起演奏音乐的命运共同体
> ：
> （1）[手]直到你的下回合开始，每当场上任意格子发生1次收款时：你移动到前方下一个属于行动序列后一名玩家的格子，不触发[结算]。
> （2）若此卡打出后（1）效果未产生作用，将此卡返回手牌，不触发乐队技能的[自动]（3）效果。

### C-CRYCHIC-destiny-01

* **Quote:** 「（1）[手]直到你的下回合开始，每当场上任意格子发生1次收款时：你移动到前方下一个属于行动序列后一名玩家的格子，不触发[结算]。」
* **Trigger:** a 「收款」 (money collection on any tile) during the window that
  opens when this [手] is played and closes at the user's next turn start.
* **Condition:** the card's (1) is live; the collection is a 「收款」.
* **Effect:** the user moves (no settlement) to the next tile ahead that
  belongs to the player after them in the 行动序列.
* **Frame:** only the user's `pos` moves; no settle-side money / house / draw.
* **Rulings & OPEN:**
  * **OPEN-收款** -- 「收款」 is not defined in the rulebook body. The text
    determines only that *some* collection on *any* tile arms the move; which
    ledger legs count (rent? gain? 分摊?) is undecided. This clause specifies
    only the move itself once a collection is taken as given.
  * **OPEN-行动序列后一名** -- the next player in act order is the seat after
    the user in 回合顺序; the text does not say what happens when that player
    owns no tile ahead (loop? skip? stop?). Undecided.
* **Executable:** not yet written. The window is cross-turn and 「收款」 is
  OPEN; a contract would have to invent the trigger set. Documented instead.
* **Testable parts observed elsewhere:** the play itself is accepted
  (`rb_crychic::destiny_together_plays`).

### C-CRYCHIC-destiny-02

* **Quote:** 「（2）若此卡打出后（1）效果未产生作用，将此卡返回手牌，不触发乐队技能的[自动]（3）效果。」
* **Trigger:** the window of (1) closes (user's next turn start) with (1)
  having produced no move.
* **Condition:** (1) never moved the user.
* **Effect:** the card returns to the user's hand. The return does **not** fire
  band skill [自动]（3） (the 4→5 crystal).
* **Frame:** only the card's zone (field/hand) moves; band crystals unchanged.
* **Rulings & OPEN:** band [自动]（3） is `C-CRYCHIC-band-03`; 「不触发…[自动]（3）效果」
  is the exemption.
* **Executable:** not yet written (depends on the same OPEN window).

---

## CRYCHIC:主唱太拼命了 (`vocalist`)

**Source:** `cards.json#CRYCHIC:主唱太拼命了`
**Quote:** 「主唱太拼命了：[反击]一次性向其他玩家[支付]至少5000资金时：免除此次[支付]。」

### C-CRYCHIC-vocalist-01

* **ID:** `C-CRYCHIC-vocalist-01`
* **Quote:** 「[反击]一次性向其他玩家[支付]至少5000资金时：免除此次[支付]。」
* **Trigger:** a [反击] window on a one-shot payment of >= 5000 from the user
  to another player.
* **Condition:** the payment amount is >= 5000 and is one transfer (not a
  split of a larger total).
* **Effect:** the payment is waived: neither side's money moves for this leg.
* **Frame:** `money:*` unchanged for this leg; no other path moves.
* **Rulings & OPEN:** 「一次性」 rules out a 分摊 leg; 分摊 itself is
  OPEN-分摊.
* **Executable:** `crychic_vocalist_waives_big_payment` (asserts the payer's
  money is unchanged after the counter).

---

## CRYCHIC:优雅的呐喊 (`elegant`)

**Source:** `cards.json#CRYCHIC:优雅的呐喊`
**Quote:** 「优雅的呐喊：[反击]你在自己的回合外受到抽卡效果时：可打出此卡，在你的下回合结束时抽1张卡。」

### C-CRYCHIC-elegant-01

* **ID:** `C-CRYCHIC-elegant-01`
* **Quote:** 「[反击]你在自己的回合外受到抽卡效果时：可打出此卡，在你的下回合结束时抽1张卡。」
* **Trigger:** a [反击] window the user answers while they are **not** the
  turn player and a draw effect is targeting them.
* **Condition:** the user is out of turn; the effect is a draw.
* **Effect:** the card is discarded as a [反击]; at the **end of the user's
  next turn** they draw exactly 1 card.
* **Frame:** the counter step: only the counter card's zone; the later draw
  step: only the user's hand/draw/discard.
* **Rulings & OPEN:** 「回合外」 is the turn player being someone else.
* **Executable:** `crychic_elegant_is_a_counter_in_hand` pins the card as a
  held [反击]. The full window + deferred draw is **not contracted**: the
  live sheet has no 「让一名其他玩家抽卡」 card, and the only redirect seam
  (二叶筑紫 (1)) does not open its prompt on the draw of
  通用:10次招募（1回限定） in this harness. See § Findings for the setup gap.

---

## CRYCHIC:初演大成功 (`debut`)

**Source:** `cards.json#CRYCHIC:初演大成功`
**Quote:** 「初演大成功：打出此卡后，本回合内你的资金不会下降，但拍卖与写明不受资金变动效果影响的情况除外。回合结束后：获得1层[眩晕]，并向乐队技能卡添加1个[奇迹水晶]。」

### C-CRYCHIC-debut-01

* **ID:** `C-CRYCHIC-debut-01`
* **Quote:** 「打出此卡后，本回合内你的资金不会下降，但拍卖与写明不受资金变动效果影响的情况除外。」
* **Trigger:** any money-losing step of the user for the rest of the turn the
  card was played.
* **Condition:** the card was played this turn; the loss is not an auction and
  not a payment the book marks as immune to money-change effects.
* **Effect:** the user's money does not fall.
* **Frame:** `money:P_user` never decreases; other players' money may move
  (they may still receive).
* **Rulings & OPEN:** the auction exemption and 「写明不受资金变动效果影响」
  (mortgage / redeem / force-buy, per 基础[结算]) are out of scope.
* **Executable:** `c_crychic_debut_no_drop` (armed on the play step) and the
  driving assertion in `crychic_debut_blocks_rent_decrease` (rent the same
  turn).

### C-CRYCHIC-debut-02

* **ID:** `C-CRYCHIC-debut-02`
* **Quote:** 「回合结束后：获得1层[眩晕]，并向乐队技能卡添加1个[奇迹水晶]。」
* **Trigger:** the end of the turn the card was played.
* **Condition:** the card was played this turn.
* **Effect:** the user gains 1 layer of [眩晕] (`stun` +1) and the band skill
  card gains 1 [奇迹水晶].
* **Frame:** only `state:P_user:stun` and `crystals:P_user:<band skill>`.
* **Rulings & OPEN:** upstream prints [眩晕]; the existing global vocabulary
  and executable use [晕眩] / `stun`. This text sync adds no new status behavior.
* **Executable:** `c_crychic_debut_turn_end` and
  `crychic_debut_turn_end_stun_and_crystal`.

---

## CRYCHIC:去唱卡拉ok吧 (`karaoke`)

**Source:** `cards.json#CRYCHIC:去唱卡拉ok吧`
**Quote:** 「去唱卡拉ok吧：进行至多5次[投掷]，并选择其中1个结果，作为本回合用于确定你的移动步数的[投掷]结果。此次移动视为正常[投掷]移动。」

### C-CRYCHIC-karaoke-01

* **ID:** `C-CRYCHIC-karaoke-01`
* **Quote:** 「进行至多5次[投掷]，并选择其中1个结果，作为本回合用于确定你的移动步数的[投掷]结果。此次移动视为正常[投掷]移动。」
* **Trigger:** this card is played from hand.
* **Condition:** the user is in a state where a main move is legal.
* **Effect:** up to 5 dice are rolled; one chosen face becomes this turn's
  movement roll; the walk is a normal dice move (path, settle, CiRCLE).
* **Frame:** the chosen face's walk only; the discarded faces cause no move.
* **Rulings & OPEN:** 「至多5次」 lets the user stop early; the choice is an
  engine prompt (option list). Which faces are kept when the user re-rolls is
  the card's own dice loop, not the global re-roll.
* **Executable:** `crychic_karaoke_picks_a_roll` (asserts the landing is one
  of the rolled faces).

---

## CRYCHIC:如果能一直持续下去... (`ifonly`)

**Source:** `cards.json#CRYCHIC:如果能一直持续下去...`
**Quote:**

> 如果能一直持续下去...：
> （1）[手]依次进行以下操作：
> 1. 移除你乐队技能卡上的[奇迹水晶]。
> 2. 获得2000+500×X资金；X为上述操作移除的[奇迹水晶]数量。
> （2）[持续]你的手牌数大于等于7时：立即将此卡置入弃卡区。

### C-CRYCHIC-ifonly-01

* **ID:** `C-CRYCHIC-ifonly-01`
* **Quote:** 「（1）[手]依次进行以下操作：1. 移除你乐队技能卡上的[奇迹水晶]。2. 获得2000+500×X资金；X为上述操作移除的[奇迹水晶]数量。」
* **Trigger:** the [手] body, played from hand.
* **Condition:** the user has a band skill card with X crystals (X may be 0).
* **Effect:** all X crystals are removed from the band skill card; the user
  gains `2000 + 500*X` money.
* **Frame:** only `money:P_user`, the played card's zone, and
  `crystals:P_user:<band skill>`.
* **Executable:** `c_crychic_ifonly_cashout` +
  `crychic_ifonly_cashs_out_band_crystals` (exact `2000+500*X`, crystals 0).

### C-CRYCHIC-ifonly-02

* **ID:** `C-CRYCHIC-ifonly-02`
* **Quote:** 「（2）[持续]你的手牌数大于等于7时：立即将此卡置入弃卡区。」
* **Trigger:** a hand-size check while the [持续] is live and hand >= 7.
* **Condition:** the card is the live [持续]; hand >= 7.
* **Effect:** the card goes to the discard immediately (leaves the field).
* **Frame:** only the card's zone.
* **Rulings & OPEN:** the check fires on any hand-size change; the text does
  not name a narrower window. Base hand limit is 5 (rulebook-doc.md:126) so
  >= 7 requires a raised limit (the CRYCHIC band skill removes the limit).
* **Executable:** `crychic_ifonly_discards_at_hand_seven`.

---

## CRYCHIC:想要成为人类 (`human`)

**Source:** `cards.json#CRYCHIC:想要成为人类`
**Quote:**

> 想要成为人类：
> （1）将此卡置于场上，从1至20间选择并声明X，将其写下。每当用于确定你的移动步数的[投掷]结果小于等于X，为此卡添加1个[奇迹水晶]。
> （2）[自动]你的回合开始时，若此卡至少拥有2个[奇迹水晶]：依次进行以下操作：
> 1. 移除此卡上的全部[奇迹水晶]。
> 2. 使下次用于确定你的移动步数的[投掷]结果额外增加20-X。
> 若该次移动过程中受到[异常移动效果]影响，为此卡添加2个[奇迹水晶]。

### C-CRYCHIC-human-01

* **ID:** `C-CRYCHIC-human-01`
* **Quote:** 「（1）将此卡置于场上，从1至20间选择并声明X，将其写下。每当用于确定你的移动步数的[投掷]结果小于等于X，为此卡添加1个[奇迹水晶]。」
* **Trigger:** the play of this card (placement + declaration), then every
  move roll of the user whose face is <= X.
* **Condition:** X is declared in 1..=20 and recorded.
* **Effect:** the card sits on the field with X written down; each move roll
  <= X adds 1 [奇迹水晶] to the card.
* **Frame:** placement: the card's zone + `fprop` (the X write-down). Each
  crystal: only `crystals:P_user:human`.
* **Rulings & OPEN:** sheet 2026-10-06 新卡组卡 M2 reads 「小于等于X」
  (equal counts; supersedes an older 「小于X」).
* **Executable:** `crychic_human_crystal_on_low_roll` (declares X, rolls
  <= X, asserts +1 crystal).

### C-CRYCHIC-human-02

* **ID:** `C-CRYCHIC-human-02`
* **Quote:** 「（2）[自动]你的回合开始时，若此卡至少拥有2个[奇迹水晶]：依次进行以下操作：1. 移除此卡上的全部[奇迹水晶]。2. 使下次用于确定你的移动步数的[投掷]结果额外增加20-X。若该次移动过程中受到[异常移动效果]影响，为此卡添加2个[奇迹水晶]。」
* **Trigger:** the user's turn start, when the card holds >= 2 crystals.
* **Condition:** crystals >= 2 at turn start.
* **Effect:** all crystals are removed; the next move roll gains `+(20-X)`;
  if that move is hit by an [异常移动效果], the card gains 2 crystals.
* **Frame:** turn start: only the card's crystals + a move-modifier latch;
  the roll step: `roll` / `pos`; the abnormal-move branch: only the card's
  crystals.
* **Rulings & OPEN:** [异常移动效果] is the G-STATUS set (rulebook-doc);
  which effects are in it is that unit's clause. The `+ (20-X)` applies to
  the **roll result**, not to the walked distance.
* **Executable:** `crychic_human_turn_start_consumes_crystals` (asserts the
  two crystals are consumed at turn start). The `+(20-X)` and the abnormal-
  move branch are not yet contracted; they need a move-modifier observation
  the frame currently hides as bookkeeping (`roll:P*` is filtered).

---

## CRYCHIC:想要抓住... (`grab`)

**Source:** `cards.json#CRYCHIC:想要抓住...`
**Quote:**

> 想要抓住...：
> （1）获得1层[停留]。
> （2）你的下回合开始前，当第一位其他玩家[经过]你时：在那名玩家[结算]前，你立刻向前移动1格并[结算]。
> （3）你的下回合开始前，若没有玩家[经过]你，你在回合开始时立即选择并[传送]至一个与自身所在格正上，正下，正左，正右[直线距离]最近的格子（可穿过地图，不可为自身所在格）并[结算]，视为你的[主要移动]。

### C-CRYCHIC-grab-01

* **ID:** `C-CRYCHIC-grab-01`
* **Quote:** 「（1）获得1层[停留]。」
* **Trigger:** this card is played.
* **Condition:** none beyond the play.
* **Effect:** the user gains 1 layer of [停留] (`stay` +1).
* **Frame:** only `state:P_user:stay`.
* **Executable:** `c_crychic_grab_stay` + `crychic_grab_grants_stay`.

### C-CRYCHIC-grab-02

* **Quote:** 「（2）你的下回合开始前，当第一位其他玩家[经过]你时：在那名玩家[结算]前，你立刻向前移动1格并[结算]。」
* **Trigger:** the first other player who [经过] the user before the user's
  next turn start.
* **Condition:** the passer is not the user; the window is still open.
* **Effect:** before that player's [结算], the user moves 1 tile forward
  and [结算] themselves.
* **Frame:** only the user's `pos` + the two settle side-effects.
* **Rulings & OPEN:** **OPEN-触发结算** -- [触发结算] is undefined
  (`rulebook-doc.md` / README open index). The upstream Quote now prints [结算];
  this text sync does not close the settlement question. The clause specifies
  only the move and that a settlement follows.
* **Executable:** not yet written ([触发结算] OPEN; a pass-sequence setup is
  legal but the settle contents are undecided).

### C-CRYCHIC-grab-03

* **ID:** `C-CRYCHIC-grab-03`
* **Quote:** 「（3）你的下回合开始前，若没有玩家[经过]你，你在回合开始时立即选择并[传送]至一个与自身所在格正上，正下，正左，正右[直线距离]最近的格子（可穿过地图，不可为自身所在格）并[结算]，视为你的[主要移动]。」
* **Trigger:** the user's turn start, with no player having passed them since
  the play.
* **Condition:** the (2) branch never fired.
* **Effect:** the user chooses and [传送]s to the nearest tile in one of the
  four cardinal directions (may wrap the map; may not be the current tile),
  then [结算]; this counts as the [主要移动].
* **Frame:** only `pos` + the settle side-effects; no dice.
* **Rulings & OPEN:** OPEN-触发结算 remains open for the settlement contents
  although the upstream Quote now prints [结算]. 「直线距离最近」 with four
  candidates and ties is the test seam (pick any nearest).
* **Executable:** not yet written as a contract (the teleport-as-main-move
  settle shape is TEST-FINDINGS open item 1). The play's (1) is contracted.

---

## CRYCHIC:春日影 (`haruhikage`)

**Source:** `cards.json#CRYCHIC:春日影`
**Quote:**

> 春日影：
> （1）[特]抽到此卡时，若你的总资产大于等于20000：可选择使此卡直接从抽卡区打出，依次抽卡直至你的手牌数为6。若受到弃卡效果，中断此效果。
> （2）此卡可作为[反击]打出。使用1次CRYCHIC角色的技能。

### C-CRYCHIC-haruhikage-01

* **Quote:** 「（1）[特]抽到此卡时，若你的总资产大于等于20000：可选择使此卡直接从抽卡区打出，依次抽卡直至你的手牌数为6。若受到弃卡效果，中断此效果。」
* **Trigger:** this card is drawn, with the drawer's 总资产 >= 20000.
* **Condition:** assets >= 20000 at the draw.
* **Effect:** optional: the card plays directly from the draw pile, then the
  user draws until hand = 6; a discard effect interrupts the draw-to-6 loop.
* **Frame:** the play + the draws; the interrupt stops further draws.
* **Rulings & OPEN:**
  * 总资产 is the `assets` mirror (money + deed value), not just money.
  * **OPEN-春日影抽6** (TEST-FINDINGS G29): is each iteration of the
    draw-to-6 a replaceable draw (subject to other draw-replacing effects)?
    Undecided.
* **Executable:** not yet contracted as a full loop. A draw-triggered play is
  arranged in the harness via `set_draw` + a draw effect
  (`rb_ag::sky_fires_on_draw` idiom); the draw-to-6 loop needs the G29 ruling.

### C-CRYCHIC-haruhikage-02

* **ID:** `C-CRYCHIC-haruhikage-02`
* **Quote:** 「（2）此卡可作为[反击]打出。使用1次CRYCHIC角色的技能。」
* **Trigger:** a [反击] window in which one of the CRYCHIC character skills
  applies (the card is offered as a counter).
* **Condition:** the user holds this card; a CRYCHIC character skill's
  counter-time is live.
* **Effect:** the card is discarded as the counter; the borrowed character
  skill fires once (e.g. 长崎素世（CRYCHIC）'s cancel-rent, 椎名立希（CRYCHIC）'s
  re-roll, 丰川祥子（CRYCHIC）'s step-toward).
* **Frame:** the counter card's zone + the borrowed skill's own effect.
* **Executable:** `crychic_haruhikage_counter_uses_a_crychic_skill` (the
  rent-cancel branch).

---

## CRYCHIC:是我自己的问题 (`myown`)

**Source:** `cards.json#CRYCHIC:是我自己的问题`
**Quote:**

> 是我自己的问题：
> [反击]
> （1）[主要移动]结束时、[结算]前：打出此卡，使自己额外远离[绝对距离]最近的玩家1格。若距离最近的玩家在身前，向后移动；若与其他玩家[重叠]，可选择任意方向。
> （2）若受到[异常移动效果]影响，此卡不生效。

### C-CRYCHIC-myown-01

* **Quote:** 「（1）[主要移动]结束时、[结算]前：打出此卡，使自己额外远离[绝对距离]最近的玩家1格。若距离最近的玩家在身前，向后移动；若与其他玩家[重叠]，可选择任意方向。」
* **Trigger:** a [反击] window after the [主要移动] ends and before [结算].
* **Condition:** the main move just landed; the user is not being hit by an
  [异常移动效果] (see (2)).
* **Effect:** the user moves 1 tile **away** from the absolutely nearest
  player (backwards if the nearest is ahead; free direction if stacked).
* **Frame:** only `pos` of the user.
* **Rulings & OPEN:** OPEN-触发结算 remains open for the window edge although
  the upstream Quote now prints [结算]. 「绝对距离」 is the short way around the ring.
* **Executable:** not yet written (the settle-before window is real -- see
  `rb_crychic::haruhikage_counteracts_settle_before` -- but the nearest-player
  distance rule needs a dedicated arrange).

### C-CRYCHIC-myown-02

* **Quote:** 「（2）若受到[异常移动效果]影响，此卡不生效。」
* **Trigger:** the same window, when the move was already altered by an
  [异常移动效果].
* **Condition:** an abnormal move effect applied to this move.
* **Effect:** the card does not take effect (no extra step).
* **Frame:** nothing moves.
* **Executable:** not yet written (needs the G-STATUS [异常移动效果] set).

---

## CRYCHIC:（soyo）回到曾经 (`soyoreturn`)

**Source:** `cards.json#CRYCHIC:（soyo）回到曾经`
**Quote:**

> [长崎素世]回到曾经：
> （1）[特]抽到此卡时，立刻从抽卡区打出，并选择以下一个操作执行：
> - 将你的所有手牌放入弃卡区，然后获得弃卡数×500的资金，抽1张卡，为你的1个格子付费加盖1间房屋，然后[移除]此卡。
> - 获得1000资金，并将此卡加入手牌。
> （2）[手]获得500资金。

### C-CRYCHIC-soyoreturn-01

* **Quote:** 「（1）[特]抽到此卡时，立刻从抽卡区打出，并选择以下一个操作执行：」
* **Trigger:** this card is drawn (from the draw pile).
* **Condition:** none beyond the draw.
* **Effect:** the card plays directly from the draw pile; the user picks
  branch 1 or 2.
* **Frame:** depends on the branch.
* **Branch 1:** hand -> discard; gain `discarded * 500`; draw 1; pay to build
  1 house on one owned tile; the card is [移除] (removed from the game).
* **Branch 2:** gain 1000; the card joins the hand.
* **Rulings & OPEN:** 「付费加盖」 is the normal build price (G-SETTLE).
  Branch 1's house is mandatory (「为你的1个格子付费加盖1间房屋」).
* **Executable:** not yet contracted as a draw-triggered [特]; the [手] body
  is contracted (below). The draw idiom is `set_draw` + a draw effect.

### C-CRYCHIC-soyoreturn-02

* **ID:** `C-CRYCHIC-soyoreturn-02`
* **Quote:** 「（2）[手]获得500资金。」
* **Trigger:** the [手] body, played from hand.
* **Condition:** none.
* **Effect:** the user gains exactly 500 money.
* **Frame:** only `money:P_user` + the played card's zone.
* **Executable:** `c_crychic_soyoreturn_hand` +
  `crychic_soyoreturn_hand_gains_500`.

---

## CRYCHIC:（灯）内心的呐喊 (`tomoricry`)

**Source:** `cards.json#CRYCHIC:（灯）内心的呐喊`
**Quote:**

> [高松灯]内心的呐喊：
> （1）打出此卡时：你可重置1次“想要成为人类”所声明的X，不影响[奇迹水晶]，并获得两个X的差值×120的资金。
> （2）此卡不会被你乐队技能的[自动]（2）效果[移除]。该效果发动时，展示此卡并将其洗入抽卡区。
> （3）若你的乐队技能为“MyGO!!!!!”：打出此卡时，将此卡放置于你最早拥有的格子上。你位于此卡前后5格内时，可在时机合适时使用1个[火罐]，发动1次高松灯（MyGO!!!!!）的[主动]（1）技能。

### C-CRYCHIC-tomoricry-01

* **Quote:** 「（1）打出此卡时：你可重置1次“想要成为人类”所声明的X，不影响[奇迹水晶]，并获得两个X的差值×120的资金。」
* **Trigger:** this card is played (optional).
* **Condition:** a live 「想要成为人类」 has a written X.
* **Effect:** the X is re-declared (crystals stay); the user gains
  `(|old_X - new_X| * 2) * 120` -- 「两个X的差值」 is read as
  `2 * |ΔX| * 120`.
* **Frame:** the human card's X write-down + `money:P_user`.
* **Rulings & OPEN:** 「两个X的差值」 is ambiguous (2 * ΔX * 120, or
  (two X-values' difference) * 120). This clause records the formula as
  **OPEN-两个X差值**; the executable below asserts only the chosen reading and
  must be flipped if the book meant the other. Text sync does not close it.
* **Executable:** not yet contracted (depends on OPEN-两个X差值).

### C-CRYCHIC-tomoricry-02

* **Quote:** 「（2）此卡不会被你乐队技能的[自动]（2）效果[移除]。该效果发动时，展示此卡并将其洗入抽卡区。」
* **Trigger:** band skill [自动]（2） fires (the CRYCHIC transform).
* **Condition:** this card is in one of the user's zones.
* **Effect:** the card is **not** removed with the other CRYCHIC cards; it is
  revealed and shuffled into the draw pile.
* **Frame:** the card's zone moves to the draw pile; it is not in `event_removed`.
* **Executable:** not yet contracted (needs the full band-[自动]（2） transform).

### C-CRYCHIC-tomoricry-03

* **Quote:** 「（3）若你的乐队技能为“MyGO!!!!!”：打出此卡时，将此卡放置于你最早拥有的格子上。你位于此卡前后5格内时，可在时机合适时使用1个[火罐]，发动1次高松灯（MyGO!!!!!）的[主动]（1）技能。」
* **Trigger:** this card is played while the user's band skill is MyGO!!!!!;
  later, the user is within 5 tiles of the placed card.
* **Condition:** band skill is MyGO!!!!!; the user owns at least one tile.
* **Effect:** the card is placed on the user's earliest-owned tile; within
  5 front/back the user may spend 1 [火罐] to use 高松灯（MyGO!!!!!）'s [主动]（1）
  skill once.
* **Frame:** placement: the card's tile; the skill use: that skill's own
  effect + 1 fire.
* **Executable:** not yet contracted (cross-band; needs a MyGO band skill
  swap).

---

## CRYCHIC:（睦）从没有觉得... (`mutsumifeel`)

**Source:** `cards.json#CRYCHIC:（睦）从没有觉得...`
**Quote:**

> [若叶睦]从没有觉得...：
> （1）打出此卡时，[使用者]可以选择（2）或（3）效果之一发动。
> （2）使用乐队技能卡上的3个[奇迹水晶]；不足3个时，改为全部使用。然后依次进行以下操作：
> 1. 立即执行乐队技能的[自动]（2）效果。
> 2. 弃1张卡。
> （3）依次进行以下操作：
> 1. [移除]此卡，并向抽卡区加入1张“表演的本能”。
> 2. 将手牌与弃卡区的全部卡放入抽卡区，并洗切。
> 3. 抽2张卡。
> 你本回合的移动以“CiRCLE”为起点，不触发起点地块效果。

### C-CRYCHIC-mutsumifeel-01

* **Quote:** 「（1）打出此卡时，[使用者]可以选择（2）或（3）效果之一发动。」
* **Trigger:** this card is played.
* **Condition:** none.
* **Effect:** a choice prompt of (2) vs (3); exactly one branch runs.
* **Frame:** the chosen branch's own effects.
* **Executable:** the choice is observed in
  `rb_crychic::mutsumi_crychic_card_choice`; not contracted here (the branch
  bodies are the real clauses).

### C-CRYCHIC-mutsumifeel-02

* **Quote:** 「（2）使用乐队技能卡上的3个[奇迹水晶]；不足3个时，改为全部使用。然后依次进行以下操作：1. 立即执行乐队技能的[自动]（2）效果。2. 弃1张卡。」
* **Trigger:** branch (2) of the play.
* **Condition:** the band skill card has >= 0 crystals.
* **Effect:** min(3, crystals) crystals are removed; band skill [自动]（2） runs
  immediately; the user discards 1 card.
* **Frame:** the band card's crystals + band-[自动]（2）'s own effects + one discard.
* **Rulings & OPEN:** the reference to [自动]（2） does not name a band. Whether it
  means the current band or CRYCHIC, and how removal cash-out interacts, remain
  the existing BACKLOG questions; this text sync does not settle them.
* **Executable:** not yet contracted (needs band [自动]（2） to be runnable in the
  middle of a card play).

### C-CRYCHIC-mutsumifeel-03

* **ID:** (doc only; executable pending)
* **Quote:** 「（3）依次进行以下操作：1. [移除]此卡，并向抽卡区加入1张“表演的本能”。2. 将手牌与弃卡区的全部卡放入抽卡区，并洗切。3. 抽2张卡。你本回合的移动以“CiRCLE”为起点，不触发起点地块效果。」
* **Trigger:** branch (3) of the play.
* **Condition:** none.
* **Effect:** the card is [移除] (removed from the game); 「表演的本能」
  (`Mujica:（睦/mortis）表演的本能`) is added to the draw pile; hand and
  discard are shuffled into the draw; the user draws 2; this turn's move
  starts from CiRCLE (no start-tile effect).
* **Frame:** card zones + the 2 draws; `pos` starts the walk at CiRCLE.
* **Rulings & OPEN:** the exact card id of 「表演的本能」 is the live-sheet
  `Mujica:（睦/mortis）表演的本能` (the text names it without a band prefix).
  「不触发起点地块效果」 suppresses the CiRCLE start hook.
* **Executable:** not yet contracted (the shuffle + move-from-CiRCLE pair is
  two transitions).

---

## CRYCHIC:（祥子）带领着大家 (`sakilead`)

**Source:** `cards.json#CRYCHIC:（祥子）带领着大家`
**Quote:**

> [丰川祥子]带领着大家：
> 回合开始时，若你与其他玩家[重叠]：可打出此卡，并记录那些玩家。你的下次[主要移动]结果对那些玩家一起执行。
> 你先进行[结算]，此后其他玩家按行动顺序依次进行[结算]。上述[结算]中进行的[支付]金额减半。

### C-CRYCHIC-sakilead-01

* **Quote:** 「回合开始时，若你与其他玩家[重叠]：可打出此卡，并记录那些玩家。」
* **Trigger:** the user's turn start, sharing a tile with >= 1 other player.
* **Condition:** overlap at turn start.
* **Effect:** the card may be played; the overlapping players are recorded.
* **Frame:** the card's zone + a record of seats.
* **Executable:** not yet contracted (the record is an internal latch).

### C-CRYCHIC-sakilead-02

* **Quote:** 「你的下次[主要移动]结果对那些玩家一起执行。你先进行[结算]，此后其他玩家按行动顺序依次进行[结算]。」
* **Trigger:** the next [主要移动] after the play.
* **Condition:** players were recorded.
* **Effect:** the same move result is applied to each recorded player; the
  user [结算]s first, then the others in 行动顺序.
* **Frame:** each participant's `pos` + their own settle side-effects.
* **Rulings & OPEN:** OPEN-触发结算 remains open although the upstream Quote
  now prints [结算]; 行动顺序 is the turn order.
* **Executable:** not yet contracted (multi-player walk).

### C-CRYCHIC-sakilead-03

* **Quote:** 「上述[结算]中进行的[支付]金额减半。」
* **Trigger:** each [结算] of the shared move.
* **Condition:** the [结算] involves a [支付].
* **Effect:** the payment amount is halved.
* **Frame:** the payment leg's money.
* **Rulings & OPEN:** TEST-FINDINGS open item 4 (two halvings stack to ¼)
  applies if another half-rate effect is live; 「支付金额」 covers shaped
  payments (user ruling 2026-10-06 on 祥，移动).
* **Executable:** not yet contracted.

---

## CRYCHIC:（立希）即便比不上... (`rikireroll`)

**Source:** `cards.json#CRYCHIC:（立希）即便比不上...`
**Quote:** 「[椎名立希]即便比不上...：[反击]进入移动阶段后、[结算]前：可打出此卡，重新[投掷]1次。你可继续重新[投掷]，直至结果与本回合内你[投掷]过的所有结果都不同为止。」

### C-CRYCHIC-rikireroll-01

* **ID:** `C-CRYCHIC-rikireroll-01`
* **Quote:** 「[反击]进入移动阶段后、[结算]前：可打出此卡，重新[投掷]1次。你可继续重新[投掷]，直至结果与本回合内你[投掷]过的所有结果都不同为止。」
* **Trigger:** a [反击] window after entering the movement phase and before
  [结算]; the existing executable observes it after the move roll.
* **Condition:** the result must differ from every result the user has [投掷]ed
  this turn; the existing test arranges a prior move roll.
* **Effect:** the user may re-roll, repeating until the new face differs from
  every face already rolled this turn; that face becomes the move.
* **Frame:** `roll` / `pos` only (the discarded faces cause no walk).
* **Rulings & OPEN:** OPEN-触发结算 remains open for the window edge although
  the upstream Quote now prints [结算]. 「本回合内你[投掷]过的所有结果」
  includes faces from cards like 去唱卡拉ok吧.
* **Executable:** `crychic_rikireroll_counter_rerolls` (asserts the counter
  is offered after the move roll and resolves a re-roll).

---

## Character skill: 高松灯（CRYCHIC）跌跌撞撞... (`tomoriskill`)

**Source:** `data/characters.json#高松灯（CRYCHIC）`
**Quote:**

> [资源]：
> （1）[火罐]：初始1，上限1。
> [自动]：
> （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
> （2）用于确定自己移动步数的[投掷]结果小于等于6时：立即获得1层[停留]，并在回合结束时[结算]。
> [主动]：
> （1）自己的回合内任意时刻：可使用1个[火罐]，移除自己1层[停留]。

Contract IDs retain the old local order: `tomoriskill-02` is upstream
[主动]（1）, while `tomoriskill-03` is upstream [自动]（2）; they are not
upstream effect numbers.

### C-CRYCHIC-tomoriskill-01

* **Quote:** 「[资源]：（1）[火罐]：初始1，上限1。 [自动]：（1）自己每次[经过]CiRCLE时：获得1个[火罐]。」
* **Trigger:** [经过] CiRCLE (tile #1 / index 0).
* **Condition:** fire count < cap.
* **Effect:** +1 [火罐]; the cap is 1 (initial 1).
* **Frame:** `state:P_user:fire` only.
* **Executable:** not yet contracted as a walk-past (the walk is a multi-
  event step). The cap is pinned by `rb_crychic::tomori_skill_fire_on_circle`
  (`fire_max == 1`).

### C-CRYCHIC-tomoriskill-02

* **Quote:** 「[主动]：（1）自己的回合内任意时刻：可使用1个[火罐]，移除自己1层[停留]。」
* **Trigger:** a skill press during the user's turn.
* **Condition:** fire >= 1 and stay >= 1.
* **Effect:** fire -1, stay -1.
* **Frame:** `state:P_user:fire` and `state:P_user:stay` only.
* **Executable:** not yet contracted (the skill press is `Table::skill`).

### C-CRYCHIC-tomoriskill-03

* **ID:** `C-CRYCHIC-tomoriskill-03`
* **Quote:** 「[自动]：（2）用于确定自己移动步数的[投掷]结果小于等于6时：立即获得1层[停留]，并在回合结束时[结算]。」
* **Trigger:** a roll result used to determine the user's movement steps, <= 6.
* **Condition:** none.
* **Effect:** +1 [停留] immediately; [结算] at end of turn. The existing
  observation that the walk is cancelled by the stay is retained, not added
  to the new Quote.
* **Frame:** `state:P_user:stay` + the deferred settle.
* **Executable:** `crychic_tomoriskill_low_roll_grants_stay`.

---

## Character skill: 长崎素世（CRYCHIC）雨中祈晴 (`soyoskill`)

**Source:** `data/characters.json#长崎素世（CRYCHIC）`
**Quote:** 「[主动]：（1）其他玩家在自己拥有的格子上[结算]时：可取消那次[支付]，使自己的下回合[主要移动]改为[传送]至触发此技能的格子。」

### C-CRYCHIC-soyoskill-01

* **ID:** `C-CRYCHIC-soyoskill-01`
* **Quote:** 「[主动]：（1）其他玩家在自己拥有的格子上[结算]时：可取消那次[支付]，使自己的下回合[主要移动]改为[传送]至触发此技能的格子。」
* **Trigger:** another player [结算]s (and would [支付]) on a tile the user owns.
* **Condition:** the tile is owned by the user; the other player is not the
  user.
* **Effect:** optional: the [支付] is cancelled; the user's next [主要移动]
  becomes a [传送] to that tile (one-shot).
* **Frame:** the cancel: the payment leg's money; the teleport: only the
  user's `pos` + that tile's settle.
* **Executable:** `crychic_soyoskill_cancel_arms_teleport` (cancel + the
  one-shot teleport on the next main move).

---

## Character skill: 椎名立希（CRYCHIC）克服劣等感 (`rikiskill`)

**Source:** `data/characters.json#椎名立希（CRYCHIC）`
**Quote:**

> [主动]：
> （1）用于确定自己移动步数的[投掷]结果，严格小于其他玩家中上一次用于确定移动步数的[投掷]结果，且那次结果不大于20、自己本回合未使用技能时，获得一层[劣等感]状态
> [劣等感]状态：在进行确定自己移动步数的[投掷]后可重新[投掷]1次，并使用第二次的结果，然后移除该状态。

### C-CRYCHIC-rikiskill-01

* **Quote:** 「[主动]：（1）用于确定自己移动步数的[投掷]结果，严格小于其他玩家中上一次用于确定移动步数的[投掷]结果，且那次结果不大于20、自己本回合未使用技能时，获得一层[劣等感]状态。 [劣等感]状态：在进行确定自己移动步数的[投掷]后可重新[投掷]1次，并使用第二次的结果，然后移除该状态。」
* **Trigger:** the user's movement-step roll is strictly less than the last
  other player's movement-step roll (that roll <= 20), and the user has not
  used a skill this turn.
* **Condition:** a prior other-player movement-step roll exists and is <= 20.
* **Effect:** the qualifying roll grants 1 layer of [劣等感]. After a roll to
  determine the user's movement steps, the user may re-roll once, use the
  second result, then remove the status.
* **Frame:** the status latch + the applicable roll / pos.
* **Rulings & OPEN:** 「不大于20」 gates the *other* roll, not the user's. The
  new Quote no longer says 「下回合」 or 「移动前」. The existing implementation
  note remains a cross-turn re-roll latch; this text sync does not assert a
  timing change or close that uncontracted observation.
* **Executable:** not yet contracted (cross-turn re-roll latch).

---

## Character skill: 丰川祥子（CRYCHIC）你愿意和我组建乐队吗？ (`sakiskill`)

**Source:** `data/characters.json#丰川祥子（CRYCHIC）`
**Quote:**

> [资源]：
> （1）[火罐]：初始1，上限2。
> [自动]：
> （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
> （2）其他玩家的[主要移动]结束时、[结算]前，且那名玩家位于自己前后5格内：那名玩家可选择[支付]自己300资金，使其[移动终点]沿最短路径向自己靠近1格。
> （3）自己的乐队技能为“Ave Mujica”时：自己与其他玩家的距离在5格以内则处于[人偶模式]，但只有洗牌时才能为自己的乐队技能卡添加[奇迹水晶]。
> [主动]：
> （1）自己的[主要移动]结束时、[结算]前，若自己前后5格内有其他玩家：可使用1个[火罐]，选择其中1名玩家，使自己的[移动终点]沿最短路径向其靠近1格。

Contract IDs retain the old local order: `sakiskill-03` is upstream
[主动]（1）, while `sakiskill-04` is upstream [自动]（3）; they are not
upstream effect numbers.

### C-CRYCHIC-sakiskill-01

* **Quote:** 「[资源]：（1）[火罐]：初始1，上限2。 [自动]：（1）自己每次[经过]CiRCLE时：获得1个[火罐]。」
* **Trigger:** [经过] CiRCLE.
* **Condition:** fire < 2.
* **Effect:** +1 [火罐]; initial 1, cap 2.
* **Frame:** `state:P_user:fire` only.
* **Executable:** cap pinned by `rb_crychic::sakiko_crychic_skill_fire_cap`
  (`fire_max == 2`). Walk-past not contracted.

### C-CRYCHIC-sakiskill-02

* **Quote:** 「[自动]：（2）其他玩家的[主要移动]结束时、[结算]前，且那名玩家位于自己前后5格内：那名玩家可选择[支付]自己300资金，使其[移动终点]沿最短路径向自己靠近1格。」
* **Trigger:** another player's [主要移动] ends within 5 tiles of the user
  (front or back), before [结算].
* **Condition:** the distance along the ring is <= 5 either way.
* **Effect:** optional: the mover [支付]s the user 300 and the [移动终点]
  steps 1 tile toward the user (shortest path).
* **Frame:** the 300 transfer + the mover's `pos`.
* **Executable:** not yet contracted (the settle-before window is real; see
  `rb_crychic::haruhikage_counteracts_settle_before` for the window shape).

### C-CRYCHIC-sakiskill-03

* **Quote:** 「[主动]：（1）自己的[主要移动]结束时、[结算]前，若自己前后5格内有其他玩家：可使用1个[火罐]，选择其中1名玩家，使自己的[移动终点]沿最短路径向其靠近1格。」
* **Trigger:** the user's [主要移动] ends with another player within 5, before
  [结算].
* **Condition:** fire >= 1; choose one of those players.
* **Effect:** fire -1; the [移动终点] steps 1 tile toward the chosen player.
* **Frame:** `state:P_user:fire` + `pos`.
* **Executable:** not yet contracted.

### C-CRYCHIC-sakiskill-04

* **Quote:** 「[自动]：（3）自己的乐队技能为“Ave Mujica”时：自己与其他玩家的距离在5格以内则处于[人偶模式]，但只有洗牌时才能为自己的乐队技能卡添加[奇迹水晶]。」
* **Trigger:** distance to any other player <= 5 while the band skill is Ave
  Mujica.
* **Condition:** band skill is Ave Mujica.
* **Effect:** the user is in [人偶模式]; crystals on the band card may only be
  added on a reshuffle.
* **Frame:** `state:P_user:skillState`; crystal writes are gated.
* **Rulings & OPEN:** the new Quote names [人偶模式], not 「状态2」. The existing
  `skillState` observation is retained; the text sync assigns no new numeric
  state value and does not change the band-swap requirement.
* **Executable:** not yet contracted (needs a band-skill swap to Mujica).

---

## Character skill: 若叶睦（CRYCHIC）精致的人偶 (`mutsumiskill`)

**Source:** `data/characters.json#若叶睦（CRYCHIC）`
**Quote:**

> [资源]：
> （1）[火罐]：初始1，上限1。
> [自动]：
> （1）自己每次[经过]CiRCLE时：获得1个[火罐]。
> （2）游戏开始时：自己[指定]1名其他玩家。那名玩家[破产]时，自己可重新[指定]1名玩家。
> （3）自己的乐队技能为“Ave Mujica”时：回合结束时手牌数至少为3则进入[人偶模式]，严格小于3则退出[人偶模式]；只有洗牌时才能为自己的乐队技能卡添加[奇迹水晶]。
> [主动]：
> （1）自己的移动阶段开始时：可使用1个[火罐]，使此次用于确定移动步数的[投掷]结果，等于此角色[自动]（2）[指定]玩家上一次用于确定移动步数的[投掷]结果。

The retained `mutsumiskill-02` clause covers both upstream [自动]（2） and
[主动]（1）; `mutsumiskill-03` remains upstream [自动]（3）. These contract IDs
do not renumber the upstream effects.

### C-CRYCHIC-mutsumiskill-01

* **Quote:** 「[资源]：（1）[火罐]：初始1，上限1。 [自动]：（1）自己每次[经过]CiRCLE时：获得1个[火罐]。」
* **Trigger:** [经过] CiRCLE.
* **Effect:** +1 [火罐]; initial 1, cap 1.
* **Frame:** `state:P_user:fire` only.
* **Executable:** cap pinned by `rb_crychic::mutsumi_crychic_skill_fire_cap`.

### C-CRYCHIC-mutsumiskill-02

* **Quote:** 「[自动]：（2）游戏开始时：自己[指定]1名其他玩家。那名玩家[破产]时，自己可重新[指定]1名玩家。 [主动]：（1）自己的移动阶段开始时：可使用1个[火罐]，使此次用于确定移动步数的[投掷]结果，等于此角色[自动]（2）[指定]玩家上一次用于确定移动步数的[投掷]结果。」
* **Trigger:** game start for [自动]（2）'s designation; the designated player's
  [破产] for optional reselection; each movement-phase start for [主动]（1）.
* **Condition:** the initial designation is another player; [主动]（1） needs
  fire >= 1 and a designated player with a prior movement-step roll.
* **Effect:** fire -1; this movement-step [投掷] result equals the designated
  player's last such result. On that player's [破产], the designation may be
  replaced.
* **Frame:** `state:P_user:fire` + `roll`.
* **Executable:** not yet contracted.

### C-CRYCHIC-mutsumiskill-03

* **Quote:** 「[自动]：（3）自己的乐队技能为“Ave Mujica”时：回合结束时手牌数至少为3则进入[人偶模式]，严格小于3则退出[人偶模式]；只有洗牌时才能为自己的乐队技能卡添加[奇迹水晶]。」
* **Trigger:** the user's turn end while the band skill is Ave Mujica.
* **Condition:** band skill is Ave Mujica; hand >= 3 enters and hand < 3 exits.
* **Effect:** hand >= 3 -> enter [人偶模式]; hand < 3 -> exit [人偶模式]; band-card
  crystals only on reshuffle.
* **Frame:** `state:P_user:skillState`; crystal writes are gated.
* **Rulings & OPEN:** the new Quote checks at turn end and names [人偶模式], not
  「任意时刻」 / 「状态2」 / 「状态1」. The existing `skillState` observation is
  retained; this text sync alone does not assert a timing or numeric-state change.
* **Executable:** not yet contracted (needs a band-skill swap).

---

## Band skill: CRYCHIC 美好的往日幻影 (`band`)

**Source:** `data/bands.json#CRYCHIC`
**Quote:**

> 美好的往日幻影
> [资源]：
> （1）此卡的[奇迹水晶]：上限10。
> [自动]：
> （1）自己的手牌数没有上限。任何时刻，自己的手牌数至少为6时，获得[黑刀之夜]状态。无法获得或失去资金，无法从手中打出任何卡，且领取[CiRCLE奖励]时必须选择[抽卡]1张。
> （2）自己的回合结束时，若自己的抽卡区与弃卡区中均没有卡：依次进行以下操作：
> 1. [移除]自己的[黑刀之夜]状态；
> 2. [移除]此卡与自己所有区域的全部“CRYCHIC”卡；
> 3. 将自己剩余的所有手牌放入抽卡区，并加入自己选择的、角色对应的“MyGO”或“Ave Mujica”卡，直至抽卡区共有10张卡，然后洗切；
> 4. 获得角色对应的“MyGO”或“Ave Mujica”乐队技能卡，然后自己[抽卡]2张。
> （3）自己的手牌数每次从4增加至5时：为此卡添加1个[奇迹水晶]。此卡[移除]时，自己[获得]X×500资金；X为此卡上的[奇迹水晶]数量。
> [黑刀之夜]状态：
> 1. 无法获得或失去资金；
> 2. 无法主动进行会直接[消耗]或[支付]资金的动作；
> 3. 无法从手中打出任何卡；
> 4. 领取[CiRCLE奖励]时必须选择[抽卡]1张；
> 5. 手牌数量从大等于6变成小等于5时减少1层。

### C-CRYCHIC-band-01

* **ID:** `C-CRYCHIC-band-01` / `C-CRYCHIC-band-01b`
* **Quote:** 「[自动]：（1）自己的手牌数没有上限。任何时刻，自己的手牌数至少为6时，获得[黑刀之夜]状态。无法获得或失去资金，无法从手中打出任何卡，且领取[CiRCLE奖励]时必须选择[抽卡]1张。 [黑刀之夜]状态：1. 无法获得或失去资金；2. 无法主动进行会直接[消耗]或[支付]资金的动作；3. 无法从手中打出任何卡；4. 领取[CiRCLE奖励]时必须选择[抽卡]1张；5. 手牌数量从大等于6变成小等于5时减少1层。」
* **Trigger:** hand size is observed; hand >= 6 grants the status and arms its
  standing gates.
* **Condition:** hand count.
* **Effect:**
  * no hand limit (`hand_limit == None`);
  * hand >= 6: gain [黑刀之夜]; no money gain or loss, no active action that
    directly [消耗]s or [支付]s money, no plays from hand, and the CiRCLE reward
    must be [抽卡]1 (not the 2000);
  * when hand count changes from >= 6 to <= 5, remove 1 layer of the status.
* **Frame:** the status latch plus the gates: money moves and play events are
  suppressed.
* **Rulings & OPEN:** the newly quoted status and active-action restriction are
  text synchronization, not claims that every new clause is already implemented
  or contracted. The finding below remains specifically the no-play gate.
* **Executable:** `crychic_band_no_hand_limit` (`C-CRYCHIC-band-01`) and
  `crychic_band_blocks_play_at_six` (`C-CRYCHIC-band-01b`).

### C-CRYCHIC-band-02

* **Quote:** 「[自动]：（2）自己的回合结束时，若自己的抽卡区与弃卡区中均没有卡：依次进行以下操作：1. [移除]自己的[黑刀之夜]状态；2. [移除]此卡与自己所有区域的全部“CRYCHIC”卡；3. 将自己剩余的所有手牌放入抽卡区，并加入自己选择的、角色对应的“MyGO”或“Ave Mujica”卡，直至抽卡区共有10张卡，然后洗切；4. 获得角色对应的“MyGO”或“Ave Mujica”乐队技能卡，然后自己[抽卡]2张。」
* **Trigger:** the user's turn end, with draw pile and discard both empty.
* **Condition:** `draw == 0 && discard == 0`.
* **Effect:** in order: [移除] [黑刀之夜]; remove the band card and every
  CRYCHIC card in every zone; put the remaining hand into the draw pile; add the
  chosen character-corresponding MyGO or Ave Mujica cards until the draw pile
  holds 10 and shuffle; gain the matching band skill card; [抽卡]2.
* **Frame:** nearly every zone of the user + the band-skill field card and the
  [黑刀之夜] status.
* **Rulings & OPEN:**
  * 「所有区域的全部CRYCHIC卡」 includes the hand, discard, field and draw.
  * **C-CRYCHIC-tomoricry-02** exempts （灯）内心的呐喊 (revealed and shuffled
    in instead of removed).
  * 「角色对应」 ties the replacement deck/band to the user's character;
    「自己选择」 marks the selected cards. It does not by itself permit an
    arbitrary character.
  * The removal cash-out is band [自动]（3）'s last sentence.
  * The ordered [黑刀之夜] removal is quoted text; this sync does not assert a
    new implementation transition beyond the existing uncontracted transform.
* **Executable:** not yet contracted (a full band transform across 10 cards
  and a band-skill swap).

### C-CRYCHIC-band-03

* **ID:** `C-CRYCHIC-band-03`
* **Quote:** 「[资源]：（1）此卡的[奇迹水晶]：上限10。 [自动]：（3）自己的手牌数每次从4增加至5时：为此卡添加1个[奇迹水晶]。此卡[移除]时，自己[获得]X×500资金；X为此卡上的[奇迹水晶]数量。」
* **Trigger:** a hand-size change that crosses 4 -> 5; and the band card's
  removal.
* **Condition:** the crossing is exactly 4 -> 5 (not 3 -> 5 in one step? the
  text says 「从4增加至5」, so the crossing edge); the [资源] cap is 10.
* **Effect:** +1 crystal (cap 10); on removal, the user gains `X*500`.
* **Frame:** `crystals:P_user:<band>`; on removal also `money:P_user`.
* **Rulings & OPEN:** whether a jump 3 -> 5 in one draw counts is
  **OPEN-四到五** (the text names the 4 -> 5 edge). The cap now appears under
  [资源]（1）; moving that quoted structure does not change its behavior.
* **Executable:** `crychic_band_crystal_on_four_to_five` (observes a 4 -> 5
  climb via a draw effect).

---

## Open questions (this unit)

| OPEN | text | clauses |
|---|---|---|
| OPEN-收款 | 「收款」 undefined | destiny-01 |
| OPEN-行动序列后一名 | next-player tile search undefined | destiny-01 |
| OPEN-触发结算 | settlement undefined; upstream CRYCHIC Quotes now print [结算] | grab-02/03, myown-01, sakilead-02, rikireroll-01 |
| OPEN-春日影抽6 | is each draw-to-6 iteration replaceable? (TEST-FINDINGS G29) | haruhikage-01 |
| OPEN-两个X差值 | 「两个X的差值×120」 formula | tomoricry-01 |
| OPEN-四到五 | does a 3 -> 5 jump count as 「从4增加至5」? | band-03 |
| OPEN-分摊 | 分摊 undefined | vocalist-01 (「一次性」 excludes it) |

## Findings

* **C-CRYCHIC-band-01b** (genuine, stays failing): 「任何时刻，自己的手牌数至少为6时
  …无法从手中打出任何卡」 -- the engine **accepts** the play of 通用:GREAT at
  hand 6 and runs its body (money +2000, card removed). Both gates of band [自动]（1）
  are printed (no play, no money move); the play gate is not enforced. The
  driving contract `crychic_band_blocks_play_at_six` names the clause and the
  quote and stays red.
* **C-CRYCHIC-band-03** (genuine, stays failing): 「自己的手牌数每次从4增加至5时：
  为此卡添加1个[奇迹水晶]」 -- a clean 4 -> 5 draw (landing on CiRCLE, 基础[结算]
  1) leaves the band skill card's crystals at 0. Contract
  `crychic_band_crystal_on_four_to_five` stays red.
* **C-CRYCHIC-elegant-01** (setup gap, not an engine finding): the printed
  window is 「自己的回合外受到抽卡效果」. No live-sheet card simply makes another
  player draw; 二叶筑紫 (1) is the only redirect, and its hook does not open
  on 通用:10次招募（1回限定）'s draw in this harness. The deferred draw is
  therefore not contracted. Not an engine discrepancy -- the arrange is
  missing.

## Coverage note

Every numbered clause of every CRYCHIC card, character skill and the band
skill has a section above. Clauses marked **Executable: not yet written**
are the ones whose trigger or effect rests on an OPEN question, or which
need a multi-transition arrange the current harness cannot observe in one
`Step`. They are specified only to the extent the text determines.