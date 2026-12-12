# C-HHW -- Hello, Happy World! (15 cards + 5 character skills + 1 band skill)

Unit 13 owns this file and `rules/tests/tests/spec_card_hhw.rs`. Clause IDs are
`C-HHW-<slug>-<n>`.

Sources (precedence): live sheet (`docs/rulebook/cards.json`,
`data/characters.json` `text`, `data/bands.json` `text`) >
`docs/rulebook/rulebook-doc.md`. `rulebook.txt` is not authoritative.
TEST-FINDINGS §6 rulings unless superseded by newer sheet text (ignore tabs
marked 旧 / 原).

Upstream text source for this synchronization:
`/home/monopoly/bangdream-monopoly/Docs/CharacterAndCardLibrary/HelloHappyWorld.md`
(origin/main `767a181f`). Entry-level and clause Quotes below reproduce that
file's formal body text; implementation observations remain local.

Board facts used below (`data/board.json`, 「#N格」 = index `N-1`):
CiRCLE `#1` (idx 0), 水族馆 `#4` (idx 3), 弦卷集团 `#29` (idx 28),
弦卷豪宅 `#30` (idx 29), 微笑号 `#27` (idx 26), 北泽精肉店 (name lookup).

Rulings that this unit leans on (TEST-FINDINGS §6 / sheet):
* **爱心义演 rounding** (user ruling 2026-10-06): 「向上取整10」 rounds the
  *payment* up to a multiple of 10, **halved first**:
  `final = ceil((payment / 2) / 10) * 10`. An exact multiple is unchanged.
* **运动的天赋 re-roll floor** (sheet 2026-10-06 新卡组卡 F9): 「至少为10」 is
  inclusive -- a first roll of 10 is kept.
* **热气球演出 mod60** (sheet F11): a 3d20 sum of 60 wraps via `mod 60` (0),
  not tile `#60` as a raw sum. Destination is 「结果对应序号的格子」 whose
  序号 run `1..=60`.
* **Wacha Mocha** (sheet F13): 「[场]」 is the placement branch of a merged
  play; the jump is the press of the already-placed card in 运营阶段
  (upstream wording; the sheet ruling formerly said 主要阶段).

---

## Cards

### HHW:Happy, Lucky, Smile, Yeah！

**Quote:**

> [投掷]1d4mod4，对应结果1至4，沿上、下、左、右中的对应方向，[传送]至[直线距离]最远的格子。例：在弦卷豪宅[投掷]出4时，[传送]到商店街。此次[传送]视为你的[主要移动]。

* `C-HHW-hlsy-01` -- roll & direction. Source: `cards.json#HHW:Happy, Lucky, Smile, Yeah！`.
  **Quote:** 「[投掷]1d4mod4，对应结果1至4，沿上、下、左、右中的对应方向，[传送]至[直线距离]最远的格子。例：在弦卷豪宅[投掷]出4时，[传送]到商店街。此次[传送]视为你的[主要移动]。」
  **Trigger:** [手] play of this card. **Condition:** none beyond a legal play.
  **Effect:** exactly one 1d4 is rolled; results 1 / 2 / 3 / 4 correspond to
  上 / 下 / 左 / 右 respectively. Face 0 after `mod 4` is undefined
  (OPEN-HHW-DIR).
* `C-HHW-hlsy-02` -- teleport as main move.
  **Quote:** 「[投掷]1d4mod4，对应结果1至4，沿上、下、左、右中的对应方向，[传送]至[直线距离]最远的格子。例：在弦卷豪宅[投掷]出4时，[传送]到商店街。此次[传送]视为你的[主要移动]。」
  **Trigger:** same play. **Effect:** the player is [传送]ped (path = endpoint
  only) to the farthest tile in that direction; the move counts as the turn's
  [主要移动]. **Frame:** play leaves the hand to discard (non-[持续]); `pos`
  and turn main-move bookkeeping may move; nothing else may.
* **Executable:** `hlsy_teleports_and_is_the_main_move` / `hlsy_frame`.
* **OPEN-HHW-DIR:** result → direction is now explicit (1=上, 2=下, 3=左,
  4=右); `1d4mod4` producing 0 and the board geometry of 上/下/左/右 /
  「直线距离最远」 remain undefined. Only the teleport-as-main-move shape is
  specified by the existing executable.

### HHW:出发！后台之旅！

**Quote:**

> 依次进行以下操作：
> 1. 观看牌堆顶部2张卡。
> 2. 选择其中0至2张卡，以任意顺序放回；将剩余的卡翻入弃卡区。
> 3. 每翻入1张卡，获得1000资金。

* `C-HHW-backstage-01` -- look / return / discard.
  **Quote:** 「依次进行以下操作：」
  **Quote:** 「1. 观看牌堆顶部2张卡。」
  **Quote:** 「2. 选择其中0至2张卡，以任意顺序放回；将剩余的卡翻入弃卡区。」
  **Trigger:** [手] play. **Condition:** draw pile holds at least the top 2
  (a short pile is OPEN-HHW-SHORT-PILE; the text does not say).
  **Effect:** the top 2 are examined; the player returns `k ∈ [0,2]` of them
  (any order) to the draw pile and the other `2-k` enter the discard.
* `C-HHW-backstage-02` -- payout.
  **Quote:** 「3. 每翻入1张卡，获得1000资金。」
  **Effect:** user's money rises by exactly `1000 × (cards flipped to discard)`.
* **Executable:** `backstage_pays_1000_per_discard`.
* **OPEN-HHW-SHORT-PILE:** fewer than 2 cards in the draw pile.

### HHW:因为我一直相信着你

**Quote:**

> 至少还有1张其他手牌时：可[消耗]800资金，依次进行以下操作：
> 1. 公开你的卡组与手牌。
> 2. 选择1名玩家，由那名玩家从你的手牌中选择1张卡，放入弃卡区。
> 3. 由那名玩家从你的卡组中选择2张卡，加入你的手牌。
> 4. 重洗你的抽卡区。

* `C-HHW-believe-01` -- activation gate.
  **Quote:** 「至少还有1张其他手牌时：可[消耗]800资金，依次进行以下操作：」
  **Condition:** besides this card, the user holds ≥1 other hand card.
  **Effect:** a play with only this card in hand is refused.
* `C-HHW-believe-02` -- cost.
  **Quote:** 「至少还有1张其他手牌时：可[消耗]800资金，依次进行以下操作：」
  **Effect:** user's money falls by exactly 800 ([消耗] = delete money).
* `C-HHW-believe-03` -- discard one hand card.
  **Quote:** 「1. 公开你的卡组与手牌。」
  **Quote:** 「2. 选择1名玩家，由那名玩家从你的手牌中选择1张卡，放入弃卡区。」
  **Effect:** reveal the user's deck and hand; the user selects one player, and
  that selected player chooses exactly one remaining hand card (not this card,
  already played) to enter the discard. The text does not say 「其他玩家」, so
  whether the user may select themself remains OPEN-HHW-BELIEVE-CHOOSER.
* `C-HHW-believe-04` -- take two and reshuffle.
  **Quote:** 「3. 由那名玩家从你的卡组中选择2张卡，加入你的手牌。」
  **Quote:** 「4. 重洗你的抽卡区。」
  **Effect:** the same selected player chooses two cards from the user's deck
  to enter the user's hand; the user's draw zone is then reshuffled (order of
  the remainder is unspecified -- OPEN-HHW-RESHUFFLE).
* **Executable:** `believe_refuses_with_only_this_card`, `believe_contract` / `believe_cost`, `believe_frame`.
* **OPEN-HHW-BELIEVE-CHOOSER:** the selected player is now explicitly the card
  chooser for steps 2–3; whether 「选择1名玩家」 permits selecting the user
  themself is undecided.
* **OPEN-HHW-RESHUFFLE:** reshuffle of an already-shuffled pile; only the
  multiset conservation is determined.

### HHW:微笑巡逻队

**Quote:**

> 依次进行以下操作：
> 1. 付款，在任意1个自己的格子加盖1层房屋。
> 2. [投掷]3d20。
> 3. 若结果数字对应的格子可建造，在该格子额外免费加盖1层房屋。

* `C-HHW-patrol-01` -- paid build.
  **Quote:** 「1. 付款，在任意1个自己的格子加盖1层房屋。」
  **Trigger:** [手] play. **Effect:** the user pays the build cost (price
  「付款」 is the normal house cost; OPEN-HHW-PATROL-PRICE if the card means
  a different figure) and one own tile gains +1 house.
* `C-HHW-patrol-02` -- free extra house.
  **Quote:** 「2. [投掷]3d20。」
  **Quote:** 「3. 若结果数字对应的格子可建造，在该格子额外免费加盖1层房屋。」
  **Effect:** one 3d20 is rolled; the tile whose 序号 equals the result (sum
  or three faces? OPEN-HHW-PATROL-3D20) gains +1 house **for free** when it is
  可建造. **User ruling 2026-11-15: 「可建造」 carries no ownership
  restriction** -- an unowned tile or another player's tile takes the free
  house; only the tile-level vetoes (`guard_buildable`: buyable kind,
  NO_BUILD, NO_BUILD_ABOVE, mortgage, cap) refuse it. The paid half above
  stays on one's own tile. Pinned by
  `rules/tests/tests/hhw.rs::smile_patrol_free_half_builds_on_unowned_land`
  and `..._on_another_players_land`.
* **Executable:** `patrol_paid_build` / `patrol_frame`. The free 3d20 house is **not scripted**.
* **OPEN-HHW-PATROL-PRICE:** what 「付款」 amounts to.
* **OPEN-HHW-PATROL-3D20:** 3d20 as sum vs three separate tiles.
* ~~**OPEN-HHW-BUILDABLE**~~: **resolved 2026-11-15 (user ruling)** --
  「可建造格子」 is the 「[可购买格子]」 kind (rulebook-doc.md:65) minus the
  tile-level vetoes; ownership is irrelevant.

### HHW:梦幻的回礼

**Quote:**

> [反击]场上其他玩家即将被不属于你的格子收费时：打出此卡，向场上你以外任意1名玩家的1个格子进行1次[支付]。
> 若成功进行[支付]：自动使用1次你的乐队技能进行双倍[支付]，为乐队技能卡添加2个分别记录这两名玩家的[奇迹水晶]，并为将要进行[支付]的那名玩家减免等于你[支付]金额的资金。

* `C-HHW-return-01` -- counter window.
  **Quote:** 「[反击]场上其他玩家即将被不属于你的格子收费时：打出此卡，向场上你以外任意1名玩家的1个格子进行1次[支付]。」
  **Trigger:** a [反击] window when another player is about to be charged
  (收费) by a tile that is **not** the counter-user's. **Effect:** the card
  may be played in that window; 「结算优先于X」 (rulebook-doc.md:79).
* `C-HHW-return-02` -- pay a stranger's tile.
  **Quote:** 「[反击]场上其他玩家即将被不属于你的格子收费时：打出此卡，向场上你以外任意1名玩家的1个格子进行1次[支付]。」
  **Effect:** the user [支付]s an amount to one tile owned by some other
  player (the amount / price basis is OPEN-HHW-RETURN-AMOUNT).
* `C-HHW-return-03` -- band-skill double pay.
  **Quote:** 「若成功进行[支付]：自动使用1次你的乐队技能进行双倍[支付]，为乐队技能卡添加2个分别记录这两名玩家的[奇迹水晶]，并为将要进行[支付]的那名玩家减免等于你[支付]金额的资金。」
  **Condition:** the payment of the first sentence succeeded.
  **Effect:** band skill 传播笑容 [主动]（1） is used once in its 「支付双倍」
  form (not optional here -- 「自动使用」).
* `C-HHW-return-04` -- two crystals.
  **Quote:** 「若成功进行[支付]：自动使用1次你的乐队技能进行双倍[支付]，为乐队技能卡添加2个分别记录这两名玩家的[奇迹水晶]，并为将要进行[支付]的那名玩家减免等于你[支付]金额的资金。」
  **Effect:** the band-skill field instance gains exactly +2 奇迹水晶, one
  recording each of the two named players (the payee of the selected payment
  and the soon-to-pay player of the window). Crystal → player binding is not
  spelled out (OPEN-HHW-RETURN-BOOK).
* `C-HHW-return-05` -- relief.
  **Quote:** 「若成功进行[支付]：自动使用1次你的乐队技能进行双倍[支付]，为乐队技能卡添加2个分别记录这两名玩家的[奇迹水晶]，并为将要进行[支付]的那名玩家减免等于你[支付]金额的资金。」
  **Effect:** the charged player's payment falls by the amount the user paid
  in the selected payment; whether that means before or after the forced
  double remains OPEN-HHW-RETURN-RELIEF.
* **Executable:** `dream_return_is_offered_on_another_players_charge` (window
  shape only). The selected payment, band use, crystals and relief are **not scripted** -- they need a live rent window plus a successful pay and the band double.
* **OPEN-HHW-RETURN-AMOUNT:** the amount of 「进行1次[支付]」.
* **OPEN-HHW-RETURN-BOOK:** how a crystal 「记录」 a player.

### HHW:热气球演出

**Quote:**

> 依次进行以下操作：
> 1. [投掷]4次3d20mod60，并记录各次结果。
> 2. 选择其中1个结果，[传送]至该结果对应序号的格子。
> 此次[传送]视为你的[主要移动]。

* `C-HHW-balloon-01` -- four rolls.
  **Quote:** 「1. [投掷]4次3d20mod60，并记录各次结果。」
  **Trigger:** [手] play. **Effect:** four independent `3d20 mod 60` results
  are recorded. A sum of 60 wraps to 0 (ruling; 序号 `1..=60`, so `0 ≡ 60`).
* `C-HHW-balloon-02` -- pick and teleport.
  **Quote:** 「2. 选择其中1个结果，[传送]至该结果对应序号的格子。」
  **Quote:** 「此次[传送]视为你的[主要移动]。」
  **Effect:** the player picks one of the four; [传送] to that 序号 tile;
  the move is the turn's [主要移动].
* **Executable:** `balloon_teleports_to_a_chosen_result` / `balloon_frame`.

### HHW:爱心义演

**Quote:**

> 打出此卡的回合内：
> - 你进行[投掷]移动时，每初次[经过]1个属于你的格子，使你的总移动数增加2。
> - 你向其他玩家[支付]时，付款金额减半，向上取整10。
> 若弦卷心已将专属卡置于CiRCLE上，CiRCLE也算作属于弦卷心的格子。

* `C-HHW-charity-01` -- pass bonus.
  **Quote:** 「打出此卡的回合内：」
  **Quote:** 「- 你进行[投掷]移动时，每初次[经过]1个属于你的格子，使你的总移动数增加2。」
  **Trigger:** this turn, on a dice move. **Effect:** the first time the path
  [经过]s each tile the user owns, total move +2. 「初次」 = once per tile per
  move (not once per recompute? OPEN-HHW-CHARITY-RECOMPUTE).
* `C-HHW-charity-02` -- pay half.
  **Quote:** 「打出此卡的回合内：」
  **Quote:** 「- 你向其他玩家[支付]时，付款金额减半，向上取整10。」
  **Effect:** any payment the user makes **to another player** this turn is
  halved, then rounded **up** to a multiple of 10 (ruling 2026-10-06).
  Exact: `final = ceil((payment / 2) / 10) * 10`.
* `C-HHW-charity-03` -- Kokoro CiRCLE.
  **Quote:** 「若弦卷心已将专属卡置于CiRCLE上，CiRCLE也算作属于弦卷心的格子。」
  **Condition:** 弦卷心's exclusive card 「前往笑容集结的地方！」 is on
  CiRCLE. **Effect:** for that 弦卷心, CiRCLE counts as 「属于」 her for the
  first bullet.
* **Executable:** `charity_halves_payment` (140→70). The ceil-to-10 leg is
  pinned only as the printed formula in
  `charity_rounds_the_half_up_to_a_multiple_of_ten` -- **not** an engine
  assertion (no 1.5× rent source lives in this unit).
* **OPEN-HHW-CHARITY-RECOMPUTE:** whether a path recompute re-fires 「初次经过」.

### HHW:笑容大游行

**Quote:**

> （1）[反击][经过]“弦卷集团”（29号格子）时：可将此卡放置在该格子上，当次移动的[移动终点]视为“弦卷集团”地产商，并为此卡添加3个[奇迹水晶]。你的每回合结束时，移除此卡的1个[奇迹水晶]。此卡的[奇迹水晶]为0时，若此卡仍位于“弦卷集团”，将此卡放入弃卡区。
> （2）[持续][结算]后：可将“弦卷集团”格子上的此卡放置于[移动终点]格子上，并移除此卡上的全部[奇迹水晶]。
> （3）[持续]此卡位于格子上时，该格子视为与“弦卷集团”格子交换位置。任何玩家在此卡放置的格子上[结算]后，将此卡放入弃卡区。

* `C-HHW-parade-01` -- counter on passing 弦卷集团.
  **Quote:** 「（1）[反击][经过]“弦卷集团”（29号格子）时：可将此卡放置在该格子上，当次移动的[移动终点]视为“弦卷集团”地产商，并为此卡添加3个[奇迹水晶]。你的每回合结束时，移除此卡的1个[奇迹水晶]。此卡的[奇迹水晶]为0时，若此卡仍位于“弦卷集团”，将此卡放入弃卡区。」
  **Trigger:** [反击] when the user [经过]s 弦卷集团 (`#29`).
  **Effect:** the card is placed on that tile; the current move's
  [移动终点] becomes the 弦卷集团 地产商 (the 地产商 of that colour group).
* `C-HHW-parade-02` -- three crystals and decay.
  **Quote:** 「（1）[反击][经过]“弦卷集团”（29号格子）时：可将此卡放置在该格子上，当次移动的[移动终点]视为“弦卷集团”地产商，并为此卡添加3个[奇迹水晶]。你的每回合结束时，移除此卡的1个[奇迹水晶]。此卡的[奇迹水晶]为0时，若此卡仍位于“弦卷集团”，将此卡放入弃卡区。」
  **Effect:** the card gains exactly 3 奇迹水晶; the owner removes one at
  each of their turn ends; when the count hits 0 and the card is still on
  弦卷集团 it goes to the discard.
* `C-HHW-parade-03` -- relocate after settle.
  **Quote:** 「（2）[持续][结算]后：可将“弦卷集团”格子上的此卡放置于[移动终点]格子上，并移除此卡上的全部[奇迹水晶]。」
  **Trigger:** [持续], after [结算]. **Effect:** may move the card from
  弦卷集团 to the [移动终点] tile and remove all its crystals.
* `C-HHW-parade-04` -- tile swap.
  **Quote:** 「（3）[持续]此卡位于格子上时，该格子视为与“弦卷集团”格子交换位置。任何玩家在此卡放置的格子上[结算]后，将此卡放入弃卡区。」
  **Trigger:** [持续] while the card sits on a tile. **Effect:** that tile is
  treated as swapped with 弦卷集团 (for effects that name either tile).
* `C-HHW-parade-05` -- graveyard after settle.
  **Quote:** 「（3）[持续]此卡位于格子上时，该格子视为与“弦卷集团”格子交换位置。任何玩家在此卡放置的格子上[结算]后，将此卡放入弃卡区。」
  **Trigger:** after any player [结算]s on the tile the card sits on.
  **Effect:** the card goes to the discard.
* **Executable:** **not scripted** (multi-act [结算] windows; known stack overflow).
* **Rulings:** upstream now uses the defined term [结算], not the old local
  sheet's [触发结算]; historical OPEN-HHW-触发结算 is therefore moot for this
  card. The known stack overflow remains an implementation fact.

### HHW:运动的天赋

**Quote:**

> 将此卡放置于自己的场上，并在此卡上放置3个[奇迹水晶]。每回合结束时，失去此卡的1个[奇迹水晶]；数量为0时，将此卡置入弃卡区。
> 此卡在场上时：
> - 每次[投掷]，获得1次资金。起始金额为700，每次减少100，奖励下限为100。
> - 每次进行用于确定移动步数的[投掷]时，重新[投掷]，直至结果至少为10。

* `C-HHW-athletic-01` -- place with 3 crystals.
  **Quote:** 「将此卡放置于自己的场上，并在此卡上放置3个[奇迹水晶]。每回合结束时，失去此卡的1个[奇迹水晶]；数量为0时，将此卡置入弃卡区。」
  **Trigger:** [手] play. **Effect:** the card enters the user's field with
  exactly 3 crystals.
* `C-HHW-athletic-02` -- turn-end decay.
  **Quote:** 「将此卡放置于自己的场上，并在此卡上放置3个[奇迹水晶]。每回合结束时，失去此卡的1个[奇迹水晶]；数量为0时，将此卡置入弃卡区。」
  **Effect:** at the owner's each turn end, −1 crystal; at 0 the card goes
  to the discard.
* `C-HHW-athletic-03` -- per-roll payout.
  **Quote:** 「此卡在场上时：」
  **Quote:** 「- 每次[投掷]，获得1次资金。起始金额为700，每次减少100，奖励下限为100。」
  **Condition:** the card is on the field. **Effect:** each dice roll grants
  money once: first 700, then 600, … floor 100. The counter is per card
  instance across the game (「每次减少100」).
* `C-HHW-athletic-04` -- re-roll floor.
  **Quote:** 「此卡在场上时：」
  **Quote:** 「- 每次进行用于确定移动步数的[投掷]时，重新[投掷]，直至结果至少为10。」
  **Effect:** a movement roll below 10 is re-rolled until ≥ 10. 10 is
  inclusive (ruling).
* **Executable:** `athletic_places_three_crystals`,
  `athletic_decays_one_per_turn_end`,
  `athletic_re_rolls_below_ten_and_keeps_ten`,
  `athletic_pays_700_then_600_on_rolls`.

### HHW:黑衣人的补给

**Quote:**

> [反击][经过]“CiRCLE”（1号格子）时：可打出此卡，在“弦卷集团”（29号格子）上放置1个[奇迹水晶]。
> “弦卷集团”格子上拥有[奇迹水晶]时，该格子获得“CiRCLE”格子的全部效果。你[经过]“弦卷集团”格子后，移除该格子的1个[奇迹水晶]。

* `C-HHW-supply-01` -- counter window.
  **Quote:** 「[反击][经过]“CiRCLE”（1号格子）时：可打出此卡，在“弦卷集团”（29号格子）上放置1个[奇迹水晶]。」
  **Trigger:** [反击] when the user [经过]s CiRCLE (`#1`).
  **Effect:** the card may be played; a 奇迹水晶 is placed on 弦卷集团 (`#29`).
* `C-HHW-supply-02` -- CiRCLE clone.
  **Quote:** 「“弦卷集团”格子上拥有[奇迹水晶]时，该格子获得“CiRCLE”格子的全部效果。你[经过]“弦卷集团”格子后，移除该格子的1个[奇迹水晶]。」
  **Condition:** 弦卷集团 carries ≥1 crystal. **Effect:** that tile gains all
  CiRCLE effects (the CiRCLE reward / settle body). 「全部效果」 is the
  tile's printed effect set -- see OPEN-HHW-CIRCLE-FX for any CiRCLE card
  riders.
* `C-HHW-supply-03` -- remove on pass.
  **Quote:** 「“弦卷集团”格子上拥有[奇迹水晶]时，该格子获得“CiRCLE”格子的全部效果。你[经过]“弦卷集团”格子后，移除该格子的1个[奇迹水晶]。」
  **Effect:** after the user passes 弦卷集团, that tile loses 1 crystal.
* **Executable:** `supply_counter_seeds_a_crystal_on_tsuzumi`. (02)/(03) **not scripted**.

### HHW:（kkr）前往笑容集结的地方！

**Quote:**

> [支付]10000资金，视为买地花费，并将此卡置于CiRCLE上。
> 其他玩家在该格子[结算]时：向所有者[支付]6000资金，视为该格子的收款。

* `C-HHW-kkr-01` -- pay 10000.
  **Quote:** 「[支付]10000资金，视为买地花费，并将此卡置于CiRCLE上。」
  **Trigger:** [手] play. **Effect:** the user pays exactly 10000; the payment
  is treated as a land-purchase cost (so modifiers that name 「买地」 apply;
  the base amount is 10000).
* `C-HHW-kkr-02` -- place on CiRCLE.
  **Quote:** 「[支付]10000资金，视为买地花费，并将此卡置于CiRCLE上。」
  **Effect:** the card is placed on the CiRCLE tile (board-owned placement,
  not a player field).
* `C-HHW-kkr-03` -- settle rent.
  **Quote:** 「其他玩家在该格子[结算]时：向所有者[支付]6000资金，视为该格子的收款。」
  **Trigger:** another player [结算]s on CiRCLE. **Effect:** that player
  pays 6000 to the owner (「所有者」 -- the card's owner / the player who
  placed it; OPEN-HHW-KKR-OWNER if the board owns CiRCLE), treated as a tile
  collection.
* **Executable:** `kkr_pays_10000` (cost + CiRCLE placement). (3) **not scripted**.
* **OPEN-HHW-KKR-OWNER:** who 「所有者」 is when CiRCLE has no deed owner.
* **Rulings:** upstream uses [结算]; historical OPEN-HHW-触发结算 is moot here.

### HHW:（美咲）

**Quote:**

> [反击]使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可打出此卡，使用所有[火罐]，依次进行以下操作：
> 1. 选择1名位于你的[移动起点]与预定[移动终点]之间的玩家，[传送]至那名玩家所在的格子，并进行[结算]。此次[传送]视为你的[主要移动]。
> 2. 那格及相邻2格上的所有其他玩家各[支付]你500资金。

* `C-HHW-misaki-01` -- counter window.
  **Quote:** 「[反击]使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可打出此卡，使用所有[火罐]，依次进行以下操作：」
  **Trigger:** [反击] after a fire-pot movement roll, before [结算].
* `C-HHW-misaki-02` -- consume and teleport.
  **Quote:** 「[反击]使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可打出此卡，使用所有[火罐]，依次进行以下操作：」
  **Quote:** 「1. 选择1名位于你的[移动起点]与预定[移动终点]之间的玩家，[传送]至那名玩家所在的格子，并进行[结算]。此次[传送]视为你的[主要移动]。」
  **Effect:** all fire pots are used; the user [传送]s to the tile of a
  chosen player standing between 移动起点 and 预定移动终点; that tile is
  [结算]ed; the move is the turn's [主要移动].
* `C-HHW-misaki-03` -- neighbourhood charge.
  **Quote:** 「2. 那格及相邻2格上的所有其他玩家各[支付]你500资金。」
  **Effect:** every other player on that tile or the two neighbouring tiles
  (each side? OPEN-HHW-NEIGHBOUR) pays the user 500.
* **Executable:** `misaki_card_is_a_counter_not_a_hand_play`. (2)–(3) **not scripted**.
* **OPEN-HHW-NEIGHBOUR:** 「相邻2格」 -- two tiles each side, or a total of two.
* **Rulings:** upstream uses [结算]; historical OPEN-HHW-触发结算 is moot here.

### HHW:（育美）

**Quote:**

> （1）[手][投掷]2次4d20，选择其中1个结果：
> - 若选择的结果大于60：获得1000资金并抽1张卡，不放置标记。
> - 否则：将1个[育美标记]放置到该结果对应的格子上。你[经过]该标记时，可在该格子[强制停下]并获得2000资金，然后移除该标记。
> （2）[反击]在你回合外收到资金的回合结束时，可打出此卡。当前回合内，你每获得过1次资金，此卡的[投掷]次数增加1。

* `C-HHW-hagumi-01` -- two 4d20.
  **Quote:** 「（1）[手][投掷]2次4d20，选择其中1个结果：」
  **Trigger:** [手] play. **Effect:** two independent `4d20` rolls; one result
  is chosen for the following branches.
* `C-HHW-hagumi-02` -- mark or the >60 branch.
  **Quote:** 「（1）[手][投掷]2次4d20，选择其中1个结果：」
  **Quote:** 「- 若选择的结果大于60：获得1000资金并抽1张卡，不放置标记。」
  **Quote:** 「- 否则：将1个[育美标记]放置到该结果对应的格子上。你[经过]该标记时，可在该格子[强制停下]并获得2000资金，然后移除该标记。」
  **Condition:** the chosen result ≤ 60 (the 「大于60」 branch is the other branch).
  **Effect (≤60):** one 育美标记 is placed on the tile of that result.
  **Effect (>60):** gain 1000 and draw 1; no mark is placed.
* `C-HHW-hagumi-03` -- pass stop.
  **Quote:** 「- 否则：将1个[育美标记]放置到该结果对应的格子上。你[经过]该标记时，可在该格子[强制停下]并获得2000资金，然后移除该标记。」
  **Trigger:** the user [经过]s the 育美标记 placed by this card.
  **Effect:** may [强制停下] there, gain 2000, remove the mark.
* `C-HHW-hagumi-04` -- counter outside own turn.
  **Quote:** 「（2）[反击]在你回合外收到资金的回合结束时，可打出此卡。当前回合内，你每获得过1次资金，此卡的[投掷]次数增加1。」
  **Trigger:** [反击] at the end of a turn in which the user received money
  outside their own turn. **Condition:** the card is in hand.
  **Effect:** the card may be played; its 「[投掷]次数」 for the current turn
  goes up by 1 per money gain that turn.
* **Executable:** `hagumi_two_rolls_place_a_mark` (≤60 branch). >60 / (3) / (4) **not scripted**.
* **OPEN-HHW-HAGUMI-TIME:** 「[投掷]次数增加1」 -- extra 4d20s on a later activation
  of (1), or extra rolls of some other effect of the same card.

### HHW:（花音）Wacha Mocha 啪嗒进行曲

**Quote:**

> [持续]花音每次倒走时，为此卡添加1个[水母标记]。
> 运营阶段中，若此卡至少有9个[水母标记]：可以清除所有标记，依次进行以下操作：
> 1. [传送]到“水族馆”（4号格子）或“弦卷豪宅”（30号格子），视为本次[主要移动]（喊出呼诶诶～！）。
> 2. 将此卡置入弃卡区。

* `C-HHW-wacha-01` -- place and count.
  **Quote:** 「[持续]花音每次倒走时，为此卡添加1个[水母标记]。」
  **Trigger:** [场] play (placement, per the existing merged-play ruling); the
  [持续] trigger is each time 花音 walks backwards (倒走).
  **Effect:** the card enters the user's field; each backwards walk adds 1
  水母标记. 「倒走」 is not defined (OPEN-HHW-BACKWARDS) -- the counter's
  *existence* is determined, its trigger shape is not.
* `C-HHW-wacha-02` -- the jump.
  **Quote:** 「运营阶段中，若此卡至少有9个[水母标记]：可以清除所有标记，依次进行以下操作：」
  **Quote:** 「1. [传送]到“水族馆”（4号格子）或“弦卷豪宅”（30号格子），视为本次[主要移动]（喊出呼诶诶～！）。」
  **Quote:** 「2. 将此卡置入弃卡区。」
  **Trigger:** 运营阶段, card on field, ≥9 水母标记.
  **Effect:** clear all markers; [传送] to 水族馆 (`#4`) or 弦卷豪宅 (`#30`);
  the teleport is the turn's [主要移动]; the card then goes to the discard.
* **Executable:** `wacha_places_from_hand`, `wacha_jump_at_nine_markers`.
* **OPEN-HHW-BACKWARDS:** 「倒走」 (reverse movement) is not defined in the
  rulebook body (反方向移动 is an 「异常移动效果」, rulebook-doc.md:100).

### HHW:（薰）怪盗hello happy

**Quote:**

> 将此卡放置于场上（充能3，衰减1），并向1名玩家的场上放置1个[怪盗标记]。你本回合的移动阶段，可以选择在[经过]那名玩家时使自己[强制停下]，并进行[结算]。
> 此卡在场上时，所有位于薰所在格子的玩家，如果可以移动，则其[主要移动]改为[投掷]1d2确定前后方向、[投掷]1d10确定距离，并进行[结算]。

* `C-HHW-phantom-01` -- place with charge.
  **Quote:** 「将此卡放置于场上（充能3，衰减1），并向1名玩家的场上放置1个[怪盗标记]。你本回合的移动阶段，可以选择在[经过]那名玩家时使自己[强制停下]，并进行[结算]。」
  **Trigger:** [手] play. **Effect:** the card is placed on the user's field
  with 充能 3 / 衰减 1 (three charge counters, −1 per turn -- the counter
  name is not printed; OPEN-HHW-CHARGE).
* `C-HHW-phantom-02` -- plant a mark.
  **Quote:** 「将此卡放置于场上（充能3，衰减1），并向1名玩家的场上放置1个[怪盗标记]。你本回合的移动阶段，可以选择在[经过]那名玩家时使自己[强制停下]，并进行[结算]。」
  **Effect:** one 怪盗标记 is placed on one chosen player's field (the book
  does not say 「你以外」; the user's own field is OPEN).
* `C-HHW-phantom-03` -- forced stop this turn.
  **Quote:** 「将此卡放置于场上（充能3，衰减1），并向1名玩家的场上放置1个[怪盗标记]。你本回合的移动阶段，可以选择在[经过]那名玩家时使自己[强制停下]，并进行[结算]。」
  **Condition:** this turn's movement phase; the path [经过]s that player.
  **Effect:** may [强制停下] there and [结算].
* `C-HHW-phantom-04` -- Kaoru's tile rewrite.
  **Quote:** 「此卡在场上时，所有位于薰所在格子的玩家，如果可以移动，则其[主要移动]改为[投掷]1d2确定前后方向、[投掷]1d10确定距离，并进行[结算]。」
  **Condition:** the card is on the field; a player **other than 薰** who can
  move stands on 薰's tile (ruling W3-KAORU-03 / C-Q48, 2026-11-20: 「所有…玩家」
  excludes 薰, so `actor != owner` gates it and his own [主要移动] stays a
  plain d20). **Effect:** that player's [主要移动] becomes `1d2`
  (forward / backward) and `1d10` (distance), followed by [结算] as that move.
* **Executable:** `phantom_places_on_field`, `kaoru_own_main_move_on_his_tile_keeps_the_d20`. (3) **not scripted** (force-stop window is multi-act).
* **OPEN-HHW-CHARGE:** 「充能3，衰减1」's counter name and whether it is
  奇迹水晶.
* **Rulings:** upstream uses [结算]; historical OPEN-HHW-触发结算 is moot here.

---

## Character skills (`data/characters.json`, band = Hello, Happy World!)

### 弦卷心 -- 弦卷集团

**Quote:**

> [自动]：
> （1）游戏开始时：自己[获得]1000资金。
> （2）自己[经过]CiRCLE时：自己[获得]1500资金。

* `C-HHW-kokoro-01` -- opening 1000.
  **Quote:** 「（1）游戏开始时：自己[获得]1000资金。」
  **Trigger:** game start. **Effect:** money +1000 (on top of the base 10000).
  **Executable:** `kokoro_opening_bonus`.
* `C-HHW-kokoro-02` -- CiRCLE pass.
  **Quote:** 「（2）自己[经过]CiRCLE时：自己[获得]1500资金。」
  **Trigger:** the owner [经过]s CiRCLE. **Effect:** money +1500; the existing
  executable verifies this is extra to the base CiRCLE reward of 2000.
  **Executable:** `kokoro_circle_pass_extra_1500`.

### 濑田薰 -- 梦幻的王子殿下

**Quote:**

> [资源]：
> （1）[火罐]：初始0，上限7。
> [自动]：
> （1）自己每次[经过]或被[经过]时：若场上不存在[怪盗标记]，则获得1个[火罐]；若场上存在[怪盗标记]，则移除场上的1个[怪盗标记]。
> （2）自己非[传送]的[主要移动]不会[经过]移动阶段开始时场上拥有[怪盗标记]的玩家所拥有的格子。
> [主动]：
> （1）自己的运营阶段：可使用7个[火罐]，依次进行以下操作：
> 1. 在与自己[绝对距离]最近的1名玩家场上放置3个[怪盗标记]。
> 2. 使此次移动以“微笑号”为起点。

* `C-HHW-kaoru-01` -- pass pots / mark removal.
  **Quote:** 「（1）[火罐]：初始0，上限7。」
  **Quote:** 「（1）自己每次[经过]或被[经过]时：若场上不存在[怪盗标记]，则获得1个[火罐]；若场上存在[怪盗标记]，则移除场上的1个[怪盗标记]。」
  **Trigger:** [自动]（1）, each [经过] or 被[经过] of the owner.
  **Condition:** no / some 怪盗标记 on the field.
  **Effect:** +1 火罐 (initial 0, cap 7) when none exist; remove one mark when some do.
  **Executable:** `kaoru_pass_gives_one_pot_per_step`.
* `C-HHW-kaoru-02` -- seven-pot plant.
  **Quote:** 「（1）自己的运营阶段：可使用7个[火罐]，依次进行以下操作：」
  **Quote:** 「1. 在与自己[绝对距离]最近的1名玩家场上放置3个[怪盗标记]。」
  **Quote:** 「2. 使此次移动以“微笑号”为起点。」
  **Trigger:** [主动]（1）, the owner's 运营阶段. **Condition:** 7 fire pots available.
  **Effect:** use 7; place 3 怪盗标记 on the field of the player nearest by
  [绝对距离]; this move starts from 微笑号 (`#27`).
  **Executable:** `kaoru_skill_plants_three_marks_for_seven_fire` (red, Finding).
* `C-HHW-kaoru-03` -- path filter.
  **Quote:** 「（2）自己非[传送]的[主要移动]不会[经过]移动阶段开始时场上拥有[怪盗标记]的玩家所拥有的格子。」
  **Trigger:** [自动]（2）, a non-[传送] [主要移动].
  **Condition:** the set of players holding 怪盗标记 is sampled at movement
  phase start; those players own tiles. **Effect:** the path does not [经过]
  those tiles.
  **Executable:** **not scripted** (whole-walk shape).

### 北泽育美 -- 全垒打！

**Quote:**

> [资源]：
> （1）角色持有的[可乐饼]：持有上限10。
> 格子上的[可乐饼]属于格子状态；角色持有的[可乐饼]属于资源。从格子拾取时，减少对应数量的格子状态并增加等量角色资源；角色之间转交仍为资源转移。
> [自动]：
> （1）自己的每个回合开始时在“北泽精肉店”生成1个[可乐饼]。其他角色[经过]格子上的[可乐饼]时，可将其中一个拾取为那名角色持有的资源，并[支付]自己50×X资金；X为那名角色持有的[可乐饼]数量。
> （2）角色每拥有1个[可乐饼]，用于确定移动步数的[投掷]额外增加1个1d2。其他角色拥有4个[可乐饼]时，自动移除其所有[可乐饼]并使其获得一层[停留]。
> [主动]：
> （1）自己[经过]格子上的[可乐饼]时：可将其中任意个拾取为自己持有的资源。如此拾取时，可用其中1个[可乐饼]替换自己场上1个不位于[持续]卡上的其他标记。
> （2）自己[经过]其他角色时：可将自己身上的任意个[可乐饼]转移给那名角色。
> （3）自己的运营阶段：可使用4个[可乐饼]，自己[获得]1000资金。

* `C-HHW-hagumi-skill-01` -- spawn.
  **Quote:** 「（1）自己的每个回合开始时在“北泽精肉店”生成1个[可乐饼]。其他角色[经过]格子上的[可乐饼]时，可将其中一个拾取为那名角色持有的资源，并[支付]自己50×X资金；X为那名角色持有的[可乐饼]数量。」
  **Trigger:** [自动]（1）, the owner's every turn start (ruling 2026-10-29:
  「每个回合」 reads as 「你每个回合开始」, the `simple` tab -- not every
  player's turn end). **Effect:** one 可乐饼 appears on 北泽精肉店.
* `C-HHW-hagumi-skill-02` -- own pass transfer.
  **Quote:** 「（1）角色持有的[可乐饼]：持有上限10。」
  **Quote:** 「格子上的[可乐饼]属于格子状态；角色持有的[可乐饼]属于资源。从格子拾取时，减少对应数量的格子状态并增加等量角色资源；角色之间转交仍为资源转移。」
  **Quote:** 「（1）自己[经过]格子上的[可乐饼]时：可将其中任意个拾取为自己持有的资源。如此拾取时，可用其中1个[可乐饼]替换自己场上1个不位于[持续]卡上的其他标记。」
  **Trigger:** [主动]（1）, the owner [经过]s a tile holding 可乐饼.
  **Effect:** may pick up any number, subject to the held-resource cap of 10;
  picking up decreases tile state and increases the character resource by the
  same amount.
* `C-HHW-hagumi-skill-03` -- other's pass.
  **Quote:** 「（1）自己的每个回合开始时在“北泽精肉店”生成1个[可乐饼]。其他角色[经过]格子上的[可乐饼]时，可将其中一个拾取为那名角色持有的资源，并[支付]自己50×X资金；X为那名角色持有的[可乐饼]数量。」
  **Trigger:** [自动]（1）, another character [经过]s a tile holding a 可乐饼.
  **Effect:** that character may pick one up as a held resource and pay the
  owner `50 × X`, where X is that character's held 可乐饼 count. The upstream
  text does not fix whether X is sampled before or after the pickup
  (OPEN-HHW-HAGUMI-X).
* `C-HHW-hagumi-skill-04` -- replace a mark.
  **Quote:** 「（1）自己[经过]格子上的[可乐饼]时：可将其中任意个拾取为自己持有的资源。如此拾取时，可用其中1个[可乐饼]替换自己场上1个不位于[持续]卡上的其他标记。」
  **Trigger:** [主动]（1）, when the owner picks up 可乐饼 by this effect.
  **Effect:** may use one picked-up 可乐饼 to replace one other marker on the
  owner's field that is not on a [持续] card.
* `C-HHW-hagumi-skill-05` -- extra dice.
  **Quote:** 「（2）角色每拥有1个[可乐饼]，用于确定移动步数的[投掷]额外增加1个1d2。其他角色拥有4个[可乐饼]时，自动移除其所有[可乐饼]并使其获得一层[停留]。」
  **Trigger:** [自动]（2）, a movement-determining roll.
  **Condition:** a character holds `n` 可乐饼. **Effect:** that roll gains
  `n` extra `1d2`.
* `C-HHW-hagumi-skill-06` -- four-croquette punishment.
  **Quote:** 「（2）角色每拥有1个[可乐饼]，用于确定移动步数的[投掷]额外增加1个1d2。其他角色拥有4个[可乐饼]时，自动移除其所有[可乐饼]并使其获得一层[停留]。」
  **Trigger:** [自动]（2）, another character has 4 可乐饼.
  **Effect:** automatically remove all of that character's 可乐饼 and give that
  character one layer of [停留].
* `C-HHW-hagumi-skill-07` -- pass a character and transfer.
  **Quote:** 「（2）自己[经过]其他角色时：可将自己身上的任意个[可乐饼]转移给那名角色。」
  **Trigger:** [主动]（2）, the owner [经过]s another character.
  **Effect:** may transfer any number of the owner's 可乐饼 to that character;
  this remains a resource transfer.
* `C-HHW-hagumi-skill-08` -- spend four for money.
  **Quote:** 「（3）自己的运营阶段：可使用4个[可乐饼]，自己[获得]1000资金。」
  **Trigger:** [主动]（3）, the owner's 运营阶段.
  **Condition:** 4 可乐饼 available. **Effect:** use 4 and [获得] 1000 money.
* **Executable:** `hagumi_extra_d2_per_croquette` (the extra 1d2 only).
* **OPEN-HHW-HAGUMI-X:** the other-character pickup payment defines X as that
  character's held count, but does not specify pre- versus post-pickup sampling.

### 松原花音 -- 真正的迷子

**Quote:**

> [自动]：
> （1）游戏开始时：自己的起点为“弦卷豪宅”（30号格子）。
> （2）自己的移动阶段：进行2次用于确定移动步数的[投掷]，将两次结果相减，作为自己的移动格数（若为负数则反向移动）。
> （3）如果自己在三个回合内没有领取[CiRCLE奖励]：获得[呼诶诶]状态。
> [呼诶诶]状态：用于确定移动步数的[投掷]改为1d20+1d4。领取CiRCLE奖励后移除该状态。

* `C-HHW-kanon-01` -- start tile.
  **Quote:** 「（1）游戏开始时：自己的起点为“弦卷豪宅”（30号格子）。」
  **Trigger:** [自动]（1）, game start.
  **Effect:** the player starts on 弦卷豪宅 (`#30`), not CiRCLE.
  **Executable:** `kanon_starts_on_mansion`.
* `C-HHW-kanon-02` -- difference move.
  **Quote:** 「（2）自己的移动阶段：进行2次用于确定移动步数的[投掷]，将两次结果相减，作为自己的移动格数（若为负数则反向移动）。」
  **Trigger:** [自动]（2）, the owner's movement phase.
  **Effect:** two movement-determining rolls are subtracted and the signed
  result is the movement count; a negative result moves backward. Two rolls,
  not one 1d20, are determined. Historical OPEN-HHW-KANON-NEG is resolved by
  this upstream parenthetical.
  **Executable:** `kanon_moves_by_the_difference_of_two_rolls` (positive difference only).
* `C-HHW-kanon-03` -- no-reward clock and 呼诶诶 status.
  **Quote:** 「（3）如果自己在三个回合内没有领取[CiRCLE奖励]：获得[呼诶诶]状态。」
  **Quote:** 「[呼诶诶]状态：用于确定移动步数的[投掷]改为1d20+1d4。领取CiRCLE奖励后移除该状态。」
  **Trigger:** [自动]（3）, no CiRCLE reward taken within three turns.
  **Effect:** gain [呼诶诶]; while that status is present, movement-determining
  rolls become `1d20 + 1d4`; taking a CiRCLE reward removes the status.
  **Executable:** **not scripted** (three-turn clock).

### 奥泽美咲 -- 另一个我

**Quote:**

> [资源]：
> （1）[火罐]：初始0，上限2。
> [自动]：
> （1）自己每次[经过]“弦卷集团”（#29）后：获得2个[火罐]。若自己[传送]时，CiRCLE位于自己正向移动的[移动起点]与[移动终点]之间，则在自己下次[经过]“弦卷集团”前，可将“弦卷集团”额外视为CiRCLE。
> [主动]：
> （1）自己的回合开始时：可使用1个[火罐]，使本次用于确定移动步数的[投掷]额外增加1d10，且此次移动改为[传送]到移动终点。
> （2）自己使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可使用1个[火罐]，获得1层在自己的下回合开始前移除的[除外]。

* `C-HHW-misaki-skill-01` -- pass pots.
  **Quote:** 「（1）[火罐]：初始0，上限2。」
  **Quote:** 「（1）自己每次[经过]“弦卷集团”（#29）后：获得2个[火罐]。若自己[传送]时，CiRCLE位于自己正向移动的[移动起点]与[移动终点]之间，则在自己下次[经过]“弦卷集团”前，可将“弦卷集团”额外视为CiRCLE。」
  **Trigger:** [自动]（1）, after [经过]ing 弦卷集团 (`#29`).
  **Effect:** +2 火罐 (initial 0, cap 2).
  **Executable:** `misaki_pass_gives_two_fire`.
* `C-HHW-misaki-skill-02` -- CiRCLE clone on next pass.
  **Quote:** 「（1）自己每次[经过]“弦卷集团”（#29）后：获得2个[火罐]。若自己[传送]时，CiRCLE位于自己正向移动的[移动起点]与[移动终点]之间，则在自己下次[经过]“弦卷集团”前，可将“弦卷集团”额外视为CiRCLE。」
  **Trigger:** [自动]（1）, a [传送] whose positive direction has CiRCLE
  between [移动起点] and [移动终点].
  **Effect:** until the next 弦卷集团 pass, that tile may additionally be
  treated as CiRCLE.
* `C-HHW-misaki-skill-03` -- turn-start dice rider.
  **Quote:** 「（1）自己的回合开始时：可使用1个[火罐]，使本次用于确定移动步数的[投掷]额外增加1d10，且此次移动改为[传送]到移动终点。」
  **Trigger:** [主动]（1）, the owner's turn start. **Condition:** may use 1 fire pot.
  **Effect:** the movement-determining roll gains one extra `1d10` and this
  move becomes a [传送] to the movement endpoint.
  **Executable:** **not scripted**.
* `C-HHW-misaki-skill-04` -- pre-settle exile.
  **Quote:** 「（2）自己使用[火罐]进行用于确定移动步数的[投掷]后、[结算]前：可使用1个[火罐]，获得1层在自己的下回合开始前移除的[除外]。」
  **Trigger:** [主动]（2）, after a fire-pot movement roll, before [结算].
  **Condition:** may use 1 fire pot. **Effect:** gain one layer of [除外]
  that is removed before the start of the owner's **next** turn.
  **Executable:** **not scripted**.

---

## Band skill (`data/bands.json`)

### Hello, Happy World! -- 传播笑容

**Quote:**

> [自动]：
> （1）自己拥有对应[X玩家标记（HHW）]的玩家的格子[收取]资金时：移除此卡的1个对应的[X玩家标记（HHW）]，记录此次[收取]的金额（可累加）。
> [主动]：
> （1）自己向其他玩家的格子[支付]资金时：可选择[支付]双倍金额。若如此做，获得一个那名玩家的[X玩家标记（HHW）]。
> （2）自己盖房时：可依次进行以下操作：
> 1. 从盖房花费中减去此卡记录的金额（最低为0）。
> 2. 将此卡记录的金额归零。

* `C-HHW-band-01` -- optional double.
  **Quote:** 「（1）自己向其他玩家的格子[支付]资金时：可选择[支付]双倍金额。若如此做，获得一个那名玩家的[X玩家标记（HHW）]。」
  **Trigger:** [主动]（1）, paying onto another player's tile.
  **Effect:** may pay **double** the amount; if so, gain one corresponding
  [X玩家标记（HHW）] for that player.
* `C-HHW-band-02` -- record collections.
  **Quote:** 「（1）自己拥有对应[X玩家标记（HHW）]的玩家的格子[收取]资金时：移除此卡的1个对应的[X玩家标记（HHW）]，记录此次[收取]的金额（可累加）。」
  **Trigger:** [自动]（1）, a tile belonging to a player whose corresponding
  [X玩家标记（HHW）] the owner has [收取]s funds.
  **Effect:** remove one corresponding marker; the actual collection amount is
  recorded and accumulates.
* `C-HHW-band-03` -- build discount.
  **Quote:** 「（2）自己盖房时：可依次进行以下操作：」
  **Quote:** 「1. 从盖房花费中减去此卡记录的金额（最低为0）。」
  **Quote:** 「2. 将此卡记录的金额归零。」
  **Trigger:** [主动]（2）, the owner builds. **Effect:** may subtract the
  recorded amount from the build cost, with a minimum cost of 0, then reset
  the recorded amount to 0 in that order.
* **Executable:** `band_offers_a_double_payment`, `band_double_pays_twice_and_gains_a_crystal`. `C-HHW-band-03` **not scripted**.
* **OPEN-HHW-BAND-RECORD:** the storage of 「记录」 (corresponding-player
  markers + running amount). Only the marker count and the money / house
  arithmetic are directly observable.

---

## Untested clauses (and reason)

| clause | why no dedicated contract |
|---|---|
| C-HHW-hlsy-01 | face 0 and board geometry are OPEN-HHW-DIR; only the teleport shape is pinned |
| C-HHW-backstage-01 (order of return) | put-back order is player choice; count is pinned |
| C-HHW-believe-03 (which player may be selected) | OPEN-HHW-BELIEVE-CHOOSER; the discard count is pinned |
| C-HHW-patrol-02 | OPEN-HHW-PATROL-3D20; BUILDABLE is resolved; paid build is pinned |
| C-HHW-return-02..05 | need a live rent window + band double + relief; only the window offer is pinned |
| C-HHW-charity-01 | path recompute 「初次经过」 is OPEN-HHW-CHARITY-RECOMPUTE |
| C-HHW-parade-01..05 | multi-act [结算] windows; (1) also stack-overflows the engine (cross-agent t13) |
| C-HHW-supply-02/03 | CiRCLE-clone and pass-removal need a multi-act settle script |
| C-HHW-kkr-03 | needs another player's [结算] on CiRCLE (cross-agent t15 shape) |
| C-HHW-misaki-02/03 | fire-pot roll + neighbour charge; window is multi-act |
| C-HHW-hagumi-03/04 | force-stop window and turn-end [反击] |
| C-HHW-wacha-01 (倒走) | OPEN-HHW-BACKWARDS; place + jump are pinned |
| C-HHW-phantom-02..03 | mark plant is arranged via the card's own prompt |
| C-HHW-kaoru-03 | path filter is a whole-walk shape |
| C-HHW-hagumi-skill-01..04,06..08 | croquette spawn / transfer / pay / threshold / trade need a multi-turn multi-actor script |
| C-HHW-kanon-03 | three-turn CiRCLE-reward clock and status |
| C-HHW-misaki-skill-02/03/04 | teleport-clone, turn-start dice rider, pre-settle [除外] |
| C-HHW-band-03 | build discount needs a legal `build` window after the record |

## Open questions

| id | text | notes |
|---|---|---|
| OPEN-HHW-DIR | 1d4mod4 face 0; board geometry of 上/下/左/右 and 「直线距离最远」 | 1=上, 2=下, 3=左, 4=右 is now resolved by upstream |
| OPEN-HHW-SHORT-PILE | draw pile < 2 on 出发！后台之旅！ | |
| OPEN-HHW-BELIEVE-CHOOSER | whether 「选择1名玩家」 permits selecting the user | selected player is explicitly the chooser for steps 2–3 |
| OPEN-HHW-RESHUFFLE | reshuffle of an empty-remainder pile | |
| OPEN-HHW-PATROL-PRICE | 「付款」 amount on 微笑巡逻队 | |
| OPEN-HHW-PATROL-3D20 | 3d20 as sum vs three tiles | |
| OPEN-HHW-BUILDABLE | 「可建造格子」 | resolved 2026-11-15: [可购买格子] minus tile-level vetoes; ownership irrelevant |
| OPEN-HHW-RETURN-AMOUNT | amount of 「进行1次[支付]」 | |
| OPEN-HHW-RETURN-BOOK | crystal 「记录」 a player | |
| OPEN-HHW-RETURN-RELIEF | relief = pre-double or post-double amount | 传播笑容[主动]（1） is forced; relief says 「等于你[支付]金额」 |
| OPEN-HHW-CHARITY-RECOMPUTE | 「初次经过」 after path recompute | |
| OPEN-HHW-触发结算 | [触发结算] | historical local-sheet wording; upstream HHW now uses [结算], so moot for these entries |
| OPEN-HHW-CIRCLE-FX | whether 「CiRCLE格子的全部效果」 includes card riders | 黑衣人的补给 |
| OPEN-HHW-KKR-OWNER | 「所有者」 of the CiRCLE-placed card | |
| OPEN-HHW-NEIGHBOUR | 「相邻2格」 | |
| OPEN-HHW-HAGUMI-TIME | 「[投掷]次数增加1」 meaning | |
| OPEN-HHW-HAGUMI-X | 50×X samples before or after the other character picks up 可乐饼 | |
| OPEN-HHW-BACKWARDS | 「倒走」 | |
| OPEN-HHW-CHARGE | 「充能3，衰减1」 counter name | |
| OPEN-HHW-KANON-NEG | negative difference on 花音[自动]（2） | resolved by upstream: negative moves backward; existing executable still covers positive difference only |
| OPEN-HHW-BAND-RECORD | band skill 「记录」 storage | corresponding-player markers + running amount |
| OPEN-HHW-TEXT-VS-SIMPLE | `characters.json` `text` vs `simple` | 北泽育美 `simple` also has a gift-on-pass, a 4-croquette trade, and an enemy-at-4 punish now present in upstream; 松原花音 `simple` decides signed subtraction and upstream now resolves negative as backward; 濑田薰 upstream uses 「运营阶段」; 北泽育美 spawn is 「自己的每个回合开始时」 in upstream, consistent with ruling 2026-10-29 (C-HHW-hagumi-skill-01) |

## Findings

Genuine engine gaps (plain failing tests; no `#[ignore]`):

* **C-HHW-kaoru-01** -- upstream [自动]（1）: 「（1）自己每次[经过]或被[经过]时：若场上不存在[怪盗标记]，则获得1个[火罐]；若场上存在[怪盗标记]，则移除场上的1个[怪盗标记]。」
  With a live [怪盗标记] (the counter `HHW:（薰）怪盗hello happy` itself
  plants, stable key `cards:card-hhw.kaoru_thief_tok`) on another player, a
  3-step own walk granted +3 火罐 and left the mark untouched. The skill's
  existence check does not see the counter the printed card plants. Test:
  `kaoru_removes_a_phantom_mark_instead_of_a_pot`.
* **C-HHW-kaoru-02** -- upstream [主动]（1）: 「可使用7个[火罐]」 and place
  3 [怪盗标记]. The press spends the 7 火罐 (`kaoru_spend` logged) and answers
  the nearest-player pick, but places **0** [怪盗标记] (no
  `cards:card-hhw.kaoru_thief_tok` on any seat, no tile mark). Test:
  `kaoru_skill_plants_three_marks_for_seven_fire`.

Interpretations the contracts pin (not gaps):

* **C-HHW-band-01/02** -- a double-pay onto a recorded player's tile is itself
  that tile collecting, so [主动]（1）'s corresponding-player marker gain and
  [自动]（1）'s corresponding-marker removal can cancel in one settle. The
  observable at rest is the running 「记录」 (`hhw_saved`), not a net marker
  gain; the existing executable retains its engine crystal observation.
  Tests: `band_offers_a_double_payment`,
  `band_double_pays_twice_and_gains_a_crystal`.
* **C-HHW-believe-03/04** -- hand multiset is start 3, −1 played, −1 discarded,
  +2 drawn = 3 at rest. The chooser pick is a `choice` prompt of card options
  answered by option index.
