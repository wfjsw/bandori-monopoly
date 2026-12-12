# C-MUJICA -- Ave Mujica (Group Mujica)

Unit 17 owns this file and `rules/tests/tests/spec_card_mujica.rs`. Clause IDs are
`C-MUJICA-<slug>-<n>`.

Sources: live sheet (`docs/rulebook/cards.json` `Mujica:*`, the five
`data/characters.json` rows with `band == "Ave Mujica"`, and the
`data/bands.json` `Ave Mujica` row) > `docs/rulebook/rulebook-doc.md`.
`rulebook.txt` is not authoritative. TEST-FINDINGS §6 rulings unless newer
sheet text supersedes them.

Scope: 15 `Mujica:` cards, 5 character skills, 1 band skill. `Mujica:#J11`
is the upstream `unnamed` card; its stable CardDef ID remains unchanged.

---

## Cards

### C-MUJICA-人偶的箱庭

* **ID:** `C-MUJICA-人偶的箱庭-01`
* **Source:** `cards.json#Mujica:人偶的箱庭`
* **Quote:** 「使场上所有其他玩家各自选择以下一个操作执行：
  - 进行1次用于确定移动步数的[投掷]，并移动对应步数，不进行[结算]。
  - 向你[支付]X×20资金；X为该玩家正常移动到你所在格子所需的移动数。」
* **Trigger:** play of `Mujica:人偶的箱庭` from hand.
* **Condition:** every other [存活] player is offered the choice.
* **Effect:** each other player either walks their dice with no settle, or
  pays the user `X×20` where X is the clockwise tile count from them to the
  user's tile.
* **Frame:** money of the user and the payers / positions of the movers; the
  user's hand / draw / discard for the play itself.
* **Rulings & OPEN:** OPEN-触发结算 -- 「不进行[结算]」 is undefined beyond
  "do not run the landing settle". 「正常移动到你所在格子」 is read as the
  clockwise walk length (the board's only forward).
* **Executable:** `doll_garden_pay_amount` (pay branch).

* **ID:** `C-MUJICA-人偶的箱庭-02`
* **Source:** `cards.json#Mujica:人偶的箱庭`
* **Quote:** 「无法移动的玩家只能选择[支付]。」
* **Condition:** a designated player is [无法移动] (e.g. under [停留] /
  [晕眩] / [除外]).
* **Effect:** that player's prompt has only the pay branch.
* **Frame:** n/a (prompt shape).
* **Rulings & OPEN:** untested -- arranging [无法移动] mid-prompt is a
  multi-step setup the contract suite does not yet drive. Recorded so the
  clause is not lost.
* **Executable:** (none).

* **ID:** `C-MUJICA-人偶的箱庭-03`
* **Source:** `cards.json#Mujica:人偶的箱庭`
* **Quote:** 「然后，你强制移动的步数为其他玩家上述[投掷]结果之和。此次移动视为你本回合的[主要移动]。」
* **Condition:** the other players have resolved their choices.
* **Effect:** the user force-moves the sum of the others' dice; that walk is
  their [主要移动] for the turn (so it settles, and a later roll is closed).
* **Frame:** the user's `pos`, `turn.main_moved`, settle side-effects.
* **Rulings & OPEN:** if every other player paid (no dice), the sum is 0.
  The quote still says 「此次移动视为你本回合的[主要移动]」 for the sum
  walk, so a 0-step walk might still close the main move -- OPEN-花火额外回合
  is a different gap; record this as **OPEN-箱庭0步**: does a sum-0 forced
  walk count as the [主要移动] (closing a later roll)? The suite only pins
  the pay branch.
  OPEN-触发结算 applies to the others' walks, not to this one.
* **Executable:** (partially -- the pay branch pins the sum-0 case in
  `doll_garden_pay_amount`).

---

### C-MUJICA-会被骗着买水晶的人

* **ID:** `C-MUJICA-水晶-01`
* **Source:** `cards.json#Mujica:会被骗着买水晶的人`
* **Quote:** 「将场上1张卡上的1个[奇迹水晶]，移动到另一张可以放置[奇迹水晶]的卡上。」
* **Trigger:** play of `Mujica:会被骗着买水晶的人`.
* **Condition:** a field card holds ≥1 crystal and another field card can
  hold crystals.
* **Effect:** exactly one crystal moves between those two instances.
* **Frame:** `crystals:*` / `field:*` of the two holders; the user's zones.
* **Rulings & OPEN:** 「可以放置[奇迹水晶]的卡」 is not defined as a class;
  this contract uses two cards the engine already treats as crystal-bearing.
* **Executable:** `crystal_swap_moves_one`.

---

### C-MUJICA-心の雨

* **ID:** `C-MUJICA-心の雨-01`
* **Source:** `cards.json#Mujica:心の雨`
* **Quote:** 「使你前方20格内的所有玩家各自[投掷]1d20，并根据各自的结果获得对应效果：」
* **Trigger:** play of `Mujica:心の雨`.
* **Condition:** other players on the 20 tiles clockwise ahead of the user.
* **Effect:** each such player rolls 1d20. Players outside the window are
  untouched.
* **Frame:** `state:stay` of the in-range players (and the fail branch below).
* **Rulings & OPEN:** 「前方20格」 is the 20 tiles clockwise ahead (the
  board's only forward); the user's own tile is not 「前方」.
* **Executable:** `rain_stay_layers`, `rain_contract`.

* **ID:** `C-MUJICA-心の雨-02`
* **Source:** `cards.json#Mujica:心の雨`
* **Quote:** 「结果小于等于3：获得2层[停留]。结果大于3且小于等于12：获得1层[停留]。」
* **Condition:** an in-range player's d20 result.
* **Effect:** roll ≤ 12 → +1 [停留]; roll ≤ 3 → **+2** (the 2 replaces the 1,
  it does not stack on top of it).
* **Frame:** only that player's `stay` counter.
* **Rulings & OPEN:** the two result bands are mutually exclusive; rolling
  ≤3 grants 2 layers, not 1+2.
* **Executable:** `rain_stay_amount`, `rain_contract`.

* **ID:** `C-MUJICA-心の雨-03`
* **Source:** `cards.json#Mujica:心の雨`
* **Quote:** 「若未能使任何玩家获得[停留]，自己获得1层[眩晕]，并获得1000资金。」
* **Condition:** after the rolls, no player gained any [停留] layer.
* **Effect:** the user gains 1 [眩晕] and [获得] 1000.
* **Frame:** the user's `stun` / `money`.
* **Rulings & OPEN:** the quote uses [眩晕]; the rulebook's status name is
  [晕眩] (`rulebook-doc.md:97`). Both name the same `stun` counter.
* **Executable:** `rain_miss_self_stun`, `rain_contract`.

---

### C-MUJICA-无法将视线移开

* **ID:** `C-MUJICA-视线-01`
* **Source:** `cards.json#Mujica:无法将视线移开`
* **Quote:** 「使当前回合内对你打出过[反击]的所有玩家，向你选择的方向强制移动1至4格中的任意步数，并进行[结算]。」
* **Trigger:** play of `Mujica:无法将视线移开` (as [手], or as [反击] -- see
  clause 03).
* **Condition:** the set of players who played a [反击] against the user
  earlier this turn. An empty set designates nobody.
* **Effect:** each set member force-moves 1–4 tiles in the user's chosen
  direction, and settles (OPEN-触发结算).
* **Frame:** the targets' `pos` / settle side-effects.
* **Rulings & OPEN:** OPEN-触发结算. The target set is exactly 「当前回合内
  对你打出过[反击]的所有玩家」 -- not "every other player".
* **Executable:** `look_away_only_moves_counteractors` (passing, but only its
  empty-set case: a normal hand play currently moves nobody at all -- see
  Findings / ABI-03).

* **ID:** `C-MUJICA-视线-02`
* **Source:** `cards.json#Mujica:无法将视线移开`
* **Quote:** 「若[使用者]在自身回合内选择自己进行强制移动，此次移动视为其[主要移动]。」
* **Condition:** the user is among the force-moved and it is the user's turn.
* **Effect:** that forced walk is the user's [主要移动].
* **Frame:** `turn.main_moved`.
* **Rulings & OPEN:** only reachable once clause 01's target set is honoured
  (the user is not in 「对你打出过[反击]」 unless they counteracted
  themselves). Not separately tested.
* **Executable:** (none).

* **ID:** `C-MUJICA-视线-03`
* **Source:** `cards.json#Mujica:无法将视线移开`
* **Quote:** 「有玩家对你使用[反击]后，你可立即将此卡作为[反击]使用。」
* **Trigger:** a [反击] window that opens after another player's [反击]
  against the user.
* **Condition:** the card is in the user's hand and the window offers it.
* **Effect:** it may be played in that window (it is a [反击], so it resolves
  before the original X).
* **Frame:** counteraction bookkeeping.
* **Rulings & OPEN:** untested -- the harness's `counteract_offered` needs a
  counterable X with this card in hand; the suite has not yet driven that
  two-step window.
* **Executable:** (none).

---

### C-MUJICA-欢迎来到ave mujica的世界

* **ID:** `C-MUJICA-欢迎-01`
* **Source:** `cards.json#Mujica:欢迎来到ave mujica的世界`
* **Quote:** 「选择以下效果其一发动：」
* **Trigger:** play of the card.
* **Effect:** exactly one of （1） / （2） runs.
* **Frame:** whichever branch's paths only.
* **Rulings & OPEN:** the (2) branch is a [反击] (see clause 03); the (1)
  branch is the default [手].
* **Executable:** `welcome_switches_designated_state` (covers (1)).

* **ID:** `C-MUJICA-欢迎-02`
* **Source:** `cards.json#Mujica:欢迎来到ave mujica的世界`
* **Quote:** 「（1）切换任意一名玩家的[人偶模式]：已处于则退出，未处于则进入（若指定了不支持[人偶模式]的玩家则无效果）。」
* **Condition:** a designated player who supports [人偶模式] (an Ave Mujica
  character under the band skill).
* **Effect:** that player's [人偶模式] toggles (not in mode ↔ in mode).
  Designating a player without [人偶模式] support does nothing.
* **Frame:** the designated player's `skillState`.
* **Rulings & OPEN:** [人偶模式] is the mode defined by the band skill; its
  absence is not a second independent status. 「任意一名玩家」 includes the
  user; 「不支持[人偶模式]的玩家则无效果」 is a required no-op. Both gaps
  are Findings (below).
* **Executable:** `welcome_switches_designated_state` (happy path);
  `welcome_offers_self_as_well`, `welcome_no_state2_is_noop` (**failing**;
  see Findings).

* **ID:** `C-MUJICA-欢迎-03`
* **Source:** `cards.json#Mujica:欢迎来到ave mujica的世界`
* **Quote:** 「（2）[反击]当有其他玩家进入或退出[人偶模式]时，你与所有本回合进入或退出过[人偶模式]的玩家同时切换1次[人偶模式]，已处于则退出，未处于则进入；不支持[人偶模式]的玩家不受影响。」
* **Trigger:** another player enters or exits [人偶模式], as a [反击] window.
* **Effect:** the user and every player who entered or exited [人偶模式]
  this turn each toggle once, simultaneously; players without support are
  unaffected.
* **Frame:** `skillState` of those players.
* **Rulings & OPEN:** untested -- needs a [反击] window on a mode change.
* **Executable:** (none).

---

### C-MUJICA-燃尽前的线香花火

* **ID:** `C-MUJICA-花火-01`
* **Source:** `cards.json#Mujica:燃尽前的线香花火`
* **Quote:** 「（1）此卡的[奇迹水晶]：上限2。」 / 「将此卡放置于场上，并在此卡上放置2个[奇迹水晶]。」
* **Trigger:** play of the card.
* **Effect:** the card is placed on the user's field with 2 crystals (cap 2).
* **Frame:** `field:P<user>` / `crystals:P<user>`.
* **Executable:** `sparkler_places_two_crystals`.

* **ID:** `C-MUJICA-花火-02`
* **Source:** `cards.json#Mujica:燃尽前的线香花火`
* **Quote:** 「你的回合结束后：自动移除此卡的1个[奇迹水晶]，并使你获得1个额外回合。」
* **Trigger:** the user's turn ends while the card is on the field.
* **Effect:** one crystal is removed and an extra turn is granted.
* **Frame:** the card's crystal count; `extra_turns`.
* **Rulings & OPEN:** OPEN-花火额外回合 (TEST-FINDINGS §6 item 2) -- does the
  **last** crystal also grant the extra turn? The quote attaches the extra
  turn to every removal and the stun to the last; this suite checks the first
  removal's crystal drop and does not pin the last's extra turn.
* **Executable:** `sparkler_burn_and_last_stun` (first half).

* **ID:** `C-MUJICA-花火-03`
* **Source:** `cards.json#Mujica:燃尽前的线香花火`
* **Quote:** 「最后1个[奇迹水晶]移除后：将此卡置入弃卡区，并立刻使你获得2层[眩晕]。」
* **Trigger:** the crystal count reaches 0.
* **Effect:** the card leaves play for the discard (or the reshuffled draw)
  and the user gains **2** [眩晕] layers, immediately.
* **Frame:** the card's zones; the user's `stun`.
* **Rulings & OPEN:** OPEN-花火眩晕掉层 -- if the same turn-end also ticks a
  [晕眩] layer (rulebook 「每回合结束时移除一层」), does the tick run before
  or after 「立刻获得2层」? The quote's 「立刻」 asks for 2 visible after the
  effect; this contract asserts 2 and stays red while the engine leaves 1.
* **Executable:** `sparkler_burn_and_last_stun` (**failing**; see Findings).

---

### C-MUJICA-祥，移动

* **ID:** `C-MUJICA-祥移动-01`
* **Source:** `cards.json#Mujica:祥，移动`
* **Quote:** 「选择1名玩家和移动方向，依次进行以下操作：」
* **Quote:** 「强制那名玩家向你选择的方向移动3格。」
* **Trigger:** play of `Mujica:祥，移动`.
* **Condition:** a designated player (the prompt offers every player,
  including the user -- see clause 02).
* **Effect:** that player walks exactly 3 tiles in the chosen direction and
  settles.
* **Frame:** the target's `pos` and settle side-effects (rent / buy offer).
* **Rulings & OPEN:** OPEN-触发结算. 「移动3格」 is a fixed 3-tile walk, not a
  roll (the engine's `log.move_forward` confirms the shape, but the contract
  asserts the book's 3).
* **Executable:** `saki_move_forces_three_tiles`.

* **ID:** `C-MUJICA-祥移动-02`
* **Source:** `cards.json#Mujica:祥，移动`
* **Quote:** 「你可在用于确定[主要移动]步数的[投掷]前选择自己，以此次移动代替自己的[主要移动]。」
* **Condition:** the play happens before the user's main-move roll.
* **Effect:** the user may designate themself; that 3-tile walk replaces the
  [主要移动].
* **Frame:** `turn.main_moved` / `pos:P<user>`.
* **Rulings & OPEN:** untested as a main-move replacement (the suite plays
  the card from 运营 and does not assert `main_moved`).
* **Executable:** (none).

* **ID:** `C-MUJICA-祥移动-03`
* **Source:** `cards.json#Mujica:祥，移动`
* **Quote:** 「那名玩家进行[结算]；此次[结算]中进行的[支付]金额减半。」
* **Condition:** the forced walk settles on a tile that causes a payment.
* **Effect:** that payment's price is halved.
* **Frame:** the payer's and payee's money.
* **Rulings & OPEN:** TEST-FINDINGS §6: 「[支付]金额」 covers shaped payments.
  Odd halves are OPEN-取整 (this contract uses an even rent, 320 → 160).
* **Executable:** `saki_move_halves_settle_pay`.

---

### C-MUJICA-骰子已经掷下

* **ID:** `C-MUJICA-骰子-01`
* **Source:** `cards.json#Mujica:骰子已经掷下`
* **Quote:** 「将此卡放置于自身场上。本回合内，所有其他玩家无法从手牌中使用[反击]。回合结束后，将此卡放入弃卡区。」
* **Effect:** the card is placed on the user's field.
* **Frame:** `field:P<user>`.
* **Executable:** `dice_cast_places_and_goes_to_discard`.

* **ID:** `C-MUJICA-骰子-02`
* **Source:** `cards.json#Mujica:骰子已经掷下`
* **Quote:** 「本回合内，所有其他玩家无法从手牌中使用[反击]。」
* **Condition:** the card is on the field, this turn.
* **Effect:** other players cannot play a [反击] from hand.
* **Frame:** counteraction windows.
* **Rulings & OPEN:** untested -- needs a [反击] window while the card is up.
* **Executable:** (none).

* **ID:** `C-MUJICA-骰子-03`
* **Source:** `cards.json#Mujica:骰子已经掷下`
* **Quote:** 「回合结束后，将此卡放入弃卡区。」
* **Effect:** at the user's turn end the card leaves the field for the discard.
* **Frame:** `field` / `discard` / `draw` of the user.
* **Executable:** `dice_cast_places_and_goes_to_discard`.

* **ID:** `C-MUJICA-骰子-04`
* **Source:** `cards.json#Mujica:骰子已经掷下`
* **Quote:** 「此卡本身可以被[反击]。」
* **Effect:** the play opens a [反击] window.
* **Rulings & OPEN:** untested (window shape).
* **Executable:** (none).

---

### C-MUJICA-黑色生日

* **ID:** `C-MUJICA-黑色生日-01`
* **Source:** `cards.json#Mujica:黑色生日`
* **Quote:** 「你以外的每名玩家，根据其资金数额进行对应操作：资金不多于1000：向你[支付]800资金。」
* **Condition:** another player's money `<= 1000` (inclusive) and they can
  pay 800.
* **Effect:** they pay the user exactly 800. A shortfall is not a skip: the
  book's 「向你[支付]800资金」 still fires and G-BANKRUPT covers the
  bankruptcy. This clause pins solvent payers only.
* **Frame:** money of the user and the payers.
* **Rulings & OPEN:** TEST-FINDINGS §6 sheet-superseded: 「不多于1000」 is
  inclusive.
* **Executable:** `black_bday_low_pays_800`, `black_birthday_contract`.

* **ID:** `C-MUJICA-黑色生日-02`
* **Source:** `cards.json#Mujica:黑色生日`
* **Quote:** 「资金大于1000：向你分别进行2次[支付]，每次200资金。」
* **Condition:** another player's money `> 1000`; the two payments are
  processed separately.
* **Effect:** they pay 200 twice (total 400).
* **Frame:** as above.
* **Executable:** `black_bday_high_pays_400`, `black_birthday_contract`.

---

### C-MUJICA-（初华）我，无畏悲伤

*Exclusive to 三角初华 (`card.owner`).*

* **ID:** `C-MUJICA-初华-01`
* **Source:** `cards.json#Mujica:（初华）我，无畏悲伤`
* **Quote:** 「打出此卡时，若自从上一次[经过]CiRCLE后，你曾在任何[回忆地块]进行[结算]：可选择以下一个效果：」
* **Condition:** since the last [经过]CiRCLE the user settled at least one
  [回忆地块] (the skill quote names 小豆岛 / 武道馆 / 旧古河庭园).
* **Effect:** the user chooses draw 1, or set this turn's roll to any 1–6.
* **Frame:** the user's hand / draw, or `turn.fixed_roll`.
* **Rulings & OPEN:** with the gate closed the card resolves inertly (no
  choice). The gate itself needs a settle history the arrange cannot fake;
  only the closed path is tested.
* **Executable:** `uika_no_memory_offers_no_choice`.

* **ID:** `C-MUJICA-初华-02`
* **Source:** `cards.json#Mujica:（初华）我，无畏悲伤`
* **Quote:** 「抽1张卡。」 / 「将本回合用于确定你的移动步数的[投掷]结果，定义为1至6以内的任意数字。」
* **Effect:** the choice's two branches (draw 1, or define the roll 1–6).
* **Rulings & OPEN:** untested (gate closed in the suite).
* **Executable:** (none).

---

### C-MUJICA-（喵梦）

*Exclusive to 祐天寺若麦.*

* **ID:** `C-MUJICA-喵梦-01`
* **Source:** `cards.json#Mujica:（喵梦）`
* **Quote:** 「（1）将此卡放置于场上。」
* **Effect:** the card is placed on the user's field.
* **Frame:** `field:P<user>`.
* **Executable:** `nyamu_places_on_field`.

* **ID:** `C-MUJICA-喵梦-02`
* **Source:** `cards.json#Mujica:（喵梦）`
* **Quote:** 「1. 每当此卡将从正面翻至背面时：可选择使用2个[火罐]。」
* **Trigger:** a flip of this instance face-down (e.g. 祐天寺若麦 entering
  [人偶模式]).
* **Effect:** the owner may use 2 fire pots (optional). The quote does not
  name a benefit -- **OPEN-喵梦翻面**: does using the pots cancel the flip?
* **Frame:** the owner's `fire`.
* **Rulings & OPEN:** untested -- the flip is driven by another skill's
  mode entry, a multi-skill arrange the suite does not yet run.
* **Executable:** (none).

* **ID:** `C-MUJICA-喵梦-03`
* **Source:** `cards.json#Mujica:（喵梦）`
* **Quote:** 「2. 每当此卡将从背面翻至正面时：此卡的[拥有者]抽1张卡。」
* **Trigger:** a flip of this instance face-up (e.g. exiting [人偶模式]).
* **Effect:** the owner draws 1 card.
* **Frame:** the owner's hand / draw.
* **Rulings & OPEN:** untested (same as 02).
* **Executable:** (none).

---

### C-MUJICA-（海铃）

*Exclusive to 八幡海铃.*

* **ID:** `C-MUJICA-海铃-01`
* **Source:** `cards.json#Mujica:（海铃）`
* **Quote:** 「（1）将此卡放置于行动顺序在[使用者]之后的下一名玩家的场上。[使用者]的回合开始时，将此卡移动到其当前所在场地的玩家之后、行动顺序中的下一名玩家的场上。」
* **Effect:** the card is placed on the next actor's field, not the user's.
* **Frame:** `field:*`.
* **Executable:** `umiri_places_on_next_actors_field`.

* **ID:** `C-MUJICA-海铃-02`
* **Source:** `cards.json#Mujica:（海铃）`
* **Quote:** 「[使用者]的回合开始时，将此卡移动到其当前所在场地的玩家之后、行动顺序中的下一名玩家的场上。」
* **Trigger:** the user's turn start.
* **Effect:** the card slides to the next actor after its current holder.
* **Frame:** `field:*`.
* **Rulings & OPEN:** untested (needs a turn-start hop).
* **Executable:** (none).

* **ID:** `C-MUJICA-海铃-03`
* **Source:** `cards.json#Mujica:（海铃）`
* **Quote:** 「（2）[使用者]打出此卡时，以及[使用者]的回合开始时：从卡堆拿取场上有此卡的玩家的所有乐队技能卡。相同乐队技能卡的效果不可叠加，[使用者]不因此视为那个乐队的角色。」
* **Trigger:** the play, and the user's turn start.
* **Condition:** the current holder has band skill cards.
* **Effect:** the user takes those band skills; duplicates do not stack; the
  user does not count as a member of that band.
* **Frame:** `field:P<user>` (skill instances).
* **Executable:** `umiri_takes_holders_band_skill`.

* **ID:** `C-MUJICA-海铃-04`
* **Source:** `cards.json#Mujica:（海铃）`
* **Quote:** 「相同乐队技能卡的效果不可叠加」
* **Effect:** two copies of one band skill do not double its effect.
* **Rulings & OPEN:** untested as a stacking assertion.
* **Executable:** (none).

* **ID:** `C-MUJICA-海铃-05`
* **Source:** `cards.json#Mujica:（海铃）`
* **Quote:** 「（3）当此卡回到[使用者]场上时：在[使用者]的回合结束时，依次进行以下操作：1. 将此卡与[使用者]拿取的所有乐队技能卡置入弃卡区。2. 抽1张卡。」
* **Trigger:** the card returns to the user's field; at the user's turn end.
* **Effect:** this card and every taken band skill go to the discard; the
  user draws 1.
* **Frame:** `field` / `discard` / `draw` of the user.
* **Rulings & OPEN:** untested (needs the return hop).
* **Executable:** (none).

---

### C-MUJICA-（睦/mortis）表演的本能

*Exclusive to 若叶睦.*

* **ID:** `C-MUJICA-睦-01`
* **Source:** `cards.json#Mujica:（睦/mortis）表演的本能`
* **Quote:** 「此卡打出时，效果为场上其他玩家打出的上一张卡的效果。查找上一张卡时，不计入效果带有放置于场上的卡。」
* **Condition:** another player's last played card exists and is not a
  place-on-field card.
* **Effect:** this play runs that card's effect (as a copy).
* **Frame:** whatever the copied card's own effect touches.
* **Rulings & OPEN:** with no prior copyable card the play is inert. The
  exclusion 「不计入效果带有放置于场上的卡」 is not separately tested.
* **Executable:** `mortis_nothing_to_copy_is_inert`.

* **ID:** `C-MUJICA-睦-02`
* **Source:** `cards.json#Mujica:（睦/mortis）表演的本能`
* **Quote:** 「此卡复制[反击]卡时，可在符合该[反击]条件时打出。」
* **Effect:** when the copied card is a [反击], this card may be played in
  that [反击]'s timing window.
* **Rulings & OPEN:** untested (window).
* **Executable:** (none).

---

### C-MUJICA-（祥子）斩断留恋，忘却一切

*Exclusive to 丰川祥子.*

* **ID:** `C-MUJICA-祥子-01`
* **Source:** `cards.json#Mujica:（祥子）斩断留恋，忘却一切`
* **Quote:** 「抵押1张你拥有且未抵押的最贵地契，并弃置1张手牌；若无手牌，改为弃掉下一张抽到的卡。然后依次进行以下操作：」
* **Condition:** the user owns at least one un-mortgaged deed.
* **Effect:** the most expensive such deed (by printed purchase price) is
  mortgaged.
* **Frame:** `mortgaged:T<k>` and the mortgage's 50% money.
* **Rulings & OPEN:** 「最贵」 is read as the deed's printed price (tile 3
  price 3200 beats tile 1 price 3000 even with houses on tile 1).
* **Executable:** `sakiko_mortgages_most_expensive_and_teleports`.

* **ID:** `C-MUJICA-祥子-02`
* **Source:** `cards.json#Mujica:（祥子）斩断留恋，忘却一切`
* **Quote:** 「并弃置1张手牌；若无手牌，改为弃掉下一张抽到的卡。」
* **Effect:** one hand card is discarded; with an empty hand the next drawn
  card is discarded instead.
* **Frame:** the user's hand / discard / draw.
* **Executable:** `sakiko_mortgages_most_expensive_and_teleports` (hand
  branch).

* **ID:** `C-MUJICA-祥子-03`
* **Source:** `cards.json#Mujica:（祥子）斩断留恋，忘却一切`
* **Quote:** 「1. 立刻[传送]至任意可购买或已拥有的格子。2. 进行[结算]。此次[传送]作为你的[主要移动]。」
* **Effect:** the user [传送]s to any [可购买格子] or owned tile, settles,
  and that teleport is their [主要移动].
* **Frame:** the user's `pos`, settle side-effects, `turn.main_moved`.
* **Rulings & OPEN:** OPEN-触发结算.
* **Executable:** `sakiko_mortgages_most_expensive_and_teleports`.

* **ID:** `C-MUJICA-祥子-04`
* **Source:** `cards.json#Mujica:（祥子）斩断留恋，忘却一切`
* **Quote:** 「若此卡直接从抽卡区打出，你可不弃置手牌发动，或选择不发动此卡。」
* **Condition:** the card is played straight from the draw pile.
* **Effect:** the user may skip the discard, or decline the card entirely.
* **Rulings & OPEN:** untested (draw-pile play path).
* **Executable:** (none).

---

### C-MUJICA-J11 -- unnamed

*Stable CardDef ID: `Mujica:#J11`.*

* **ID:** `C-MUJICA-J11-01`
* **Source:** `cards.json#Mujica:#J11`
* **Quote:** 「将此卡置于自身场上，并为此卡添加2个[奇迹水晶]。」
* **Trigger:** play of the card from hand.
* **Effect:** place it on the user's field with 2 crystals.
* **Frame:** the user's hand / field / discard; this card's crystals.
* **Executable:** (none).

* **ID:** `C-MUJICA-J11-02`
* **Source:** `cards.json#Mujica:#J11`
* **Quote:** 「每回合结束时：移除此卡的1个[奇迹水晶]。此卡的[奇迹水晶]为0时，将此卡置入弃卡区。」
* **Trigger:** a turn ends while the card is on the field.
* **Condition:** the card has a crystal to remove.
* **Effect:** remove 1 crystal; when the count reaches 0, move this card to
  the user's discard.
* **Rulings & OPEN:** **OPEN-J11回合** -- the source says 「每回合结束时」
  without naming whose turn. Do not silently narrow it to the user's turns.
* **Executable:** (none).

* **ID:** `C-MUJICA-J11-03`
* **Source:** `cards.json#Mujica:#J11`
* **Quote:** 「在此期间，任意需要失去资金或被其他卡[指定]的时刻：可将此卡置入弃卡区，使自己及前后1格内的其他玩家各获得1层[眩晕]。」
* **Trigger:** while the card is on the field, at a moment when the user
  needs to lose money or is designated by another card.
* **Condition:** the user chooses to discard this card.
* **Effect:** move the card to the user's discard; the user and each other
  player within 1 tile before or after the user gains 1 [眩晕].
* **Rulings & OPEN:** applying the stun does not itself cancel the triggering
  money loss or designation. The source does not further define the money-loss
  or targeting moment; do not invent a cancellation rule.
* **Executable:** (none).

---

## Character skills

### C-MUJICA-初华技能 -- 三角初华 / Imprisoned XII

* **ID:** `C-MUJICA-初华技能-01`
* **Source:** `characters.json#三角初华`
* **Quote:** 「（1）[火罐]：在[人偶模式]下上限3。」 / 「（1）自己未处于[人偶模式]时：移动步数改为10加上[投掷]1d10的结果。」
* **Condition:** the user is not in [人偶模式] for the movement formula;
  the fire-pot cap of 3 applies in [人偶模式].
* **Effect:** the main move is `10 + 1d10`, not 1d20.
* **Frame:** the user's `pos`.
* **Executable:** `uika_state1_roll_is_10_plus_d10`.

* **ID:** `C-MUJICA-初华技能-02`
* **Source:** `characters.json#三角初华`
* **Quote:** 「（1）自己未处于[人偶模式]，且自己[经过]CiRCLE的回合结束后，自上一次[经过]CiRCLE以来未在任何[回忆地块]（小豆岛、武道馆、旧古河庭园）[结算]时：可在自己的下回合开始时进入[人偶模式]。」 / 「（2）自己未处于[人偶模式]并满足此角色[主动]（1）的前述条件时：可在自己[经过]CiRCLE的回合结束后，立刻获得1个新的回合。」
* **Trigger:** a turn in which the user [经过]CiRCLE ends.
* **Condition:** the user is not in [人偶模式] and no [回忆地块] settle
  occurred since the previous CiRCLE pass.
* **Effect:** the user may enter [人偶模式] at their next turn start, and may
  take an extra turn immediately.
* **Rulings & OPEN:** untested (multi-turn history).
* **Executable:** (none).

* **ID:** `C-MUJICA-初华技能-03`
* **Source:** `characters.json#三角初华`
* **Quote:** 「（2）自己处于[人偶模式]时：获得[不可阻挡]。自己进行[主要移动]并[经过]任意玩家时，那名玩家[支付]自己200资金。」 / 「（3）自己处于[人偶模式]，每次通过此角色[自动]（2）成功[收取]资金后：可选择在[结算]前额外移动[投掷]1d6的结果所对应的步数。此效果每回合最多使用4次。」
* **Condition:** the user is in [人偶模式].
* **Effect:** [不可阻挡]; during a [主要移动], every player passed pays 200;
  after each successful collect the user may walk 1d6 more before the
  landing settle, at most 4 times per turn.
* **Rulings & OPEN:** OPEN-触发结算. Untested (multi-walk).
* **Executable:** none. `uika_fire_cap_is_three` only checks the arrange
  setter (it does **not** read the skill's declared cap).

### C-MUJICA-睦技能 -- 若叶睦 / 天生的演员

* **ID:** `C-MUJICA-睦技能-01`
* **Source:** `characters.json#若叶睦`
* **Quote:** 「（1）[火罐]：初始0，上限6。」 / 「（1）自己未处于[人偶模式]，回合开始前：获得1个[火罐]。」 / 「（2）自己从手牌使用卡牌时：失去所有[火罐]。」 / 「（1）自己未处于[人偶模式]，回合开始前：可使用6个[火罐]，自己[抽卡]1张。」 / 「（2）自己未处于[人偶模式]，回合开始时且手牌数为5：可选择进入[人偶模式]。」
* **Condition:** outside [人偶模式], the pre-turn resource gain and six-pot
  draw apply; hand-card use applies whenever it occurs; the mode-entry gate
  also requires exactly 5 hand cards at turn start.
* **Effect:** gain 1 fire pot before the turn, lose all pots on hand-card
  use, optionally use 6 pots to draw 1 before the turn, and optionally enter
  [人偶模式] at turn start with 5 cards.
* **Rulings & OPEN:** the current text supersedes the old six-turn no-play
  draw and the rulebook-doc 「手牌数4或以上」 mode-entry gate. Untested.
* **Executable:** (none).

* **ID:** `C-MUJICA-睦技能-02`
* **Source:** `characters.json#若叶睦`
* **Quote:** 「（3）自己进入[人偶模式]时：依次进行以下操作：1. 将此角色卡换为上一位打出过手牌的玩家的角色卡。2. 获得新角色的初始[火罐]。3. 获得1层[睦状态]。」 / 「[睦状态]：回合结束时，如果自己的手牌数小于等于1，则退出[人偶模式]并减少1层。」
* **Quote:** 「[火罐]：一种通用资源，初始数量、上限及使用方式由对应效果规定。」 / 「[抽卡]：从抽卡区抽取卡牌。」 / 「[人偶模式]：Ave Mujica团的特有词条，处于该状态时使用对应的人偶模式技能及乐队效果；具体处理见[规则书](../RULEBOOK.md)。」
* **Effect:** on [人偶模式] entry, replace her character card with the last
  hand-player's, gain the new character's initial fire pots and 1 [睦状态];
  at turn end with ≤1 card in hand, exit [人偶模式] and remove 1 [睦状态]
  layer.
* **Rulings:** the cover is identity-only — `persona_is` / `in_group` see the
  borrowed name, the skill binding and its hook stay hers, and the borrowed
  seat keeps its own card. The borrowed **initial fire pots** are the real half
  and ride `fire::overlay`; the cover prop is display state that dies with the
  persona-skill instance. The latch names any seat (「上一位打出过手牌的玩家」).
  `set_persona` also binds the new name's skill rules on the host, so the
  freshly placed borrowed row is taken back off the field on entry -- it must
  not run its turn-start / pass-tile / abnormal-fire hooks for her.
* **Executable:** `mutsumi_cover_records_the_last_hand_player`,
  `mutsumi_latch_tracks_any_player`, `mutsumi_cover_keeps_the_borrowed_skill_off_the_field`
  (rules/tests/tests/mujica.rs).

### C-MUJICA-祥子技能 -- 丰川祥子 / 请把你们的人生交给我

* **ID:** `C-MUJICA-祥子技能-01`
* **Source:** `characters.json#丰川祥子`
* **Quote:** 「（2）自己未处于[人偶模式]并[经过]其他玩家时：可依次进行以下操作：1. 那名玩家减少X层[停留]与Y层[眩晕]，X与Y为那名玩家当前的[停留]与[眩晕]层数。2. 自己[获得](X+Y)×500资金。3. 自己获得1层[祥子XY]。」 / 「[祥子XY]：回合结束前获得X层[停留]与Y层[眩晕]，然后减少1层。」
* **Quote:** 「关键词说明（通用规则见[规则书](../RULEBOOK.md)）：」 / 「[火罐]：一种通用资源，初始数量、上限及使用方式由对应效果规定。」 / 「[反击]：卡牌响应游戏事件的效果关键词，发动时点由效果文字决定，不豁免状态限制。」 / 「[手]：卡从手中打出所触发的效果。」 / 「[停留]：具有[无法移动]限制的通用状态，在该玩家的每回合结束前自动减少1层。」 / 「[眩晕]：具有[无法移动]、无法使用[主动]技能和手卡的[手]效果、[无法收付款]限制的通用状态，在该玩家的每回合结束前自动减少1层。」 / 「[除外]：玩家棋子不视为存在于任何格子上的通用状态，在该玩家的每回合开始前自动减少1层；其余限制及减至0层时的返回规则见规则书。」 / 「[经过]：移动实际进入目标时响应，包含实际进入[移动终点]时；移动0格或原地[传送]不触发。」 / 「[获得]：直接获得资金，等同于印钱。」 / 「[人偶模式]：Ave Mujica团的特有词条，处于该状态时使用对应的人偶模式技能及乐队效果。」
* **Condition:** the user is not in [人偶模式] and passes another player.
* **Effect:** optionally transfer all X [停留] and Y [眩晕] layers from the
  passed player, gain `(X+Y)×500`, and gain 1 [祥子XY]; before turn end,
  that delayed status grants X [停留] and Y [眩晕], then loses 1 layer.
* **Executable:** (none -- pass-hook).

* **ID:** `C-MUJICA-祥子技能-02`
* **Source:** `characters.json#丰川祥子`
* **Quote:** 「（1）[火罐]：初始0，上限3。」 / 「（1）自己未处于[人偶模式]，自己的[停留]、[眩晕]、[除外]自然减少层数时：获得1个[火罐]。」 / 「（1）自己未处于[人偶模式]，回合开始时且至少有3个[火罐]：可选择进入[人偶模式]。」
* **Effect:** outside [人偶模式], gain 1 fire pot whenever one of the user's
  [停留]/[眩晕]/[除外] stacks naturally decreases (cap 3); with at least 3
  pots at turn start, the user may enter [人偶模式].
* **Executable:** none. `sakiko_fire_cap_is_three` only checks the arrange
  setter (it does **not** read the skill's declared cap).

* **ID:** `C-MUJICA-祥子技能-03`
* **Source:** `characters.json#丰川祥子`
* **Quote:** 「（2）自己进入[人偶模式]时：依次进行以下操作：1. 获得3个[火罐]。2. 选择至多1张手牌，将其余手牌放入弃卡区。」 / 「（3）自己处于[人偶模式]，每回合开始时：使用1个[火罐]，打出抽卡区顶部的1张卡，发动其不带有[反击]的[手]效果。」 / 「（4）自己处于[人偶模式]，回合结束后且有0个[火罐]：退出[人偶模式]。」 / 「（5）退出[人偶模式]时：失去所有[火罐]。」
* **Effect:** on [人偶模式] entry gain 3 pots and keep at most 1 hand card;
  each turn start in mode, use 1 pot to play the top draw-pile card's non-
  [反击] [手] effect; after turn end with 0 pots, exit mode, and on exit
  lose all remaining pots.
* **Executable:** (none).

### C-MUJICA-海铃技能 -- 八幡海铃 / 熟练的支援贝斯手

* **ID:** `C-MUJICA-海铃技能-01`
* **Source:** `characters.json#八幡海铃`
* **Quote:** 「（1）自己未处于[人偶模式]时，其他玩家可在那名玩家的回合开始时[支付]自己400资金，[指定]自己拥有的1个格子，使该格子立即对前后1格内的1名玩家进行1次半价[结算]，并使付出400资金的玩家[获得]等于自己因此取得金额的资金。直到这两名玩家的下回合结束，若自己仍未处于[人偶模式]，则不会再次通过此效果向他们收费。」
* **Condition:** the user is not in [人偶模式]; another player chooses the
  service at that player's turn start.
* **Effect:** that player pays 400 to half-settle one of the user's tiles
  against a neighbour and receives what the user collected; a per-pair
  cooldown lasts until both players' next turn end.
* **Rulings & OPEN:** the half rate is the [地产商] 「向上取整10」 style (G-SETTLE).
* **Executable:** (none -- multi-player interrupt).

* **ID:** `C-MUJICA-海铃技能-02`
* **Source:** `characters.json#八幡海铃`
* **Quote:** 「（1）[火罐]：初始0，上限4。」 / 「（2）自己未处于[人偶模式]，每两个回合没有玩家发动此角色[自动]（1）的服务时：在自己的回合开始时获得1个[火罐]。」 / 「（1）自己的回合开始时，若自己未处于[人偶模式]且[火罐]达到上限：可选择进入[人偶模式]。」
* **Effect:** outside [人偶模式], gain 1 fire pot per two turns without the
  service (cap 4); at cap, the user may enter [人偶模式] at their turn start.
* **Executable:** none. `umiri_fire_cap_is_four` only checks the arrange
  setter (it does **not** read the skill's declared cap).

* **ID:** `C-MUJICA-海铃技能-03`
* **Source:** `characters.json#八幡海铃`
* **Quote:** 「（2）自己进入[人偶模式]时：可使用X个[火罐]，依次进行以下操作：1. [指定]其他玩家的X张地契。2. 对每张被[指定]的地契，向对应玩家[支付]100+n×100资金；n为对应格子的房屋数。3. 直到[人偶模式]结束，自己与对方均分这些地契[收取]的资金。每通过此效果使用4个[火罐]，自己[抽卡]1张。」
* **Effect:** on [人偶模式] entry, use X fire pots to designate X foreign
  deeds; pay each owner `100+n×100`; while the mode lasts, split those
  tiles' rent 50/50; draw 1 per 4 pots used by this effect.
* **Rulings & OPEN:** OPEN-分摊 (「均分」) -- the split ratio is clear (half
  each) but the engine's 分摊 vocabulary is undefined in the book. Untested.
* **Executable:** (none).

### C-MUJICA-若麦技能 -- 祐天寺若麦 / 大主播喵梦亲

* **ID:** `C-MUJICA-若麦技能-01`
* **Source:** `characters.json#祐天寺若麦`
* **Quote:** 「（1）[火罐]：初始0，上限5。」 / 「（1）自己未处于[人偶模式]，每次其他玩家[支付]自己资金时：立即获得1个[火罐]，并使那次[支付]的金额增加X×100；X为自己拥有的[火罐]数量。」
* **Condition:** the user is not in [人偶模式] and another player pays them.
* **Effect:** on every such payment, +1 fire pot, then the payment is raised
  by `X×100` with X the new pot count.
* **Executable:** none. `nyamu_fire_cap_is_five` only checks the arrange
  setter (it does **not** read the skill's declared cap).

* **ID:** `C-MUJICA-若麦技能-02`
* **Source:** `characters.json#祐天寺若麦`
* **Quote:** 「（2）自己未处于[人偶模式]，任何时刻[火罐]达到上限时：立即进入[人偶模式]。」
* **Effect:** outside [人偶模式], hitting 5 pots enters the mode immediately.
* **Executable:** (none).

* **ID:** `C-MUJICA-若麦技能-03`
* **Source:** `characters.json#祐天寺若麦`
* **Quote:** 「（3）自己进入[人偶模式]时：立即将场上全部正面朝上的手卡及事件卡翻为背面朝上。直到[人偶模式]结束，场上所有背面朝上的卡无法产生效果，且不受任何效果影响。自己退出[人偶模式]后，由自己翻面的卡自动翻回。」
* **Effect:** on [人偶模式] entry flip every face-up hand/event card
  face-down; face-down cards are inert and immune until the mode ends; on
  exit, flip back only the cards this skill flipped.
* **Executable:** (none -- flip machinery).

---

## Band skill -- C-MUJICA-团技能 (Ave Mujica / 假面之下的真实)

* **ID:** `C-MUJICA-团技能-00`
* **Source:** `bands.json#Ave Mujica`
* **Quote:** 「自己可进入或退出[人偶模式]；未处于[人偶模式]不另设独立状态。」 / 「（1）游戏开始时，自己未处于[人偶模式]。」
* **Effect:** the player may enter or exit [人偶模式], starts outside it,
  and has no separate non-mode status.
* **Executable:** `band_starts_in_state1`.

* **ID:** `C-MUJICA-团技能-01`
* **Source:** `bands.json#Ave Mujica`
* **Quote:** 「（2）自己处于[人偶模式]时：[收取]与[支付]的资金改为1.5倍，只改变自己的收支，对应其他玩家的收支不变。」
* **Condition:** the user is in [人偶模式] and is one side of a
  [收取]/[支付].
* **Effect:** the user's own money movement is 1.5x; the other player's
  movement is the unscaled printed amount.
* **Frame:** money of the two sides.
* **Rulings & OPEN:** the current text says **1.5倍**; `rulebook-doc.md:232`
  「翻倍」 is superseded. The parenthetical is the whole point: a symmetric
  1.5x transfer breaks the quote. Only the user-as-payer half is tested; the
  user-as-payee (「[收取]」) half is the same arithmetic mirrored.
* **Executable:** `band_state2_pay_is_150_only_on_self` (**failing**; see
  Findings).

* **ID:** `C-MUJICA-团技能-02`
* **Source:** `bands.json#Ave Mujica`
* **Quote:** 「（1）游戏开始时，自己未处于[人偶模式]。自己处于[人偶模式]的第三回合开始时，为此卡添加1个[奇迹水晶]。」
* **Effect:** at the third turn start while in [人偶模式], the band skill
  gains 1 crystal.
* **Executable:** (none -- three-turn counter).

* **ID:** `C-MUJICA-团技能-03`
* **Source:** `bands.json#Ave Mujica`
* **Quote:** 「（1）自己处于[人偶模式]且进行1次[支付]时：可使用此卡的1个[奇迹水晶]，使此次[支付]金额减半。」
* **Effect:** while in [人偶模式], optionally use 1 crystal to halve one
  payment.
* **Executable:** (none -- optional interrupt; no harness seam).

* **ID:** `C-MUJICA-团技能-04`
* **Source:** `bands.json#Ave Mujica`
* **Quote:** 「（3）若自己的技能拥有[火罐]：进入[人偶模式]时：将[火罐]补充至上限。每回合结束时：失去1个[火罐]。回合结束后：若[火罐]为0，退出[人偶模式]。退出[人偶模式]时：失去所有剩余[火罐]。」
* **Effect:** on [人偶模式] entry pots refill to cap; each turn end −1 pot;
  after turn end at 0 pots leave the mode, and on exit lose any remainder.
* **Executable:** (none -- multi-turn).

---

## Open questions

* **OPEN-触发结算** -- undefined in the book (README index). Clauses that
  only say 「进行[结算]」 / 「不进行[结算]」 specify the walk and leave the
  settle window to G-SETTLE.
* **OPEN-花火额外回合** (TEST-FINDINGS §6 item 2) -- does the **last** crystal
  of 燃尽前的线香花火 also grant 「1个额外回合」?
* **OPEN-花火眩晕掉层** -- if the last-crystal stun is applied in the same
  turn-end as 「每回合结束时移除一层」, which runs first? The quote's
  「立刻获得2层」 asks for 2 after the effect.
* **OPEN-取整** -- rounding of 「[支付]金额减半」 on an odd price (祥，移动).
* **OPEN-分摊** -- 「均分」 in 八幡海铃 [人偶模式] (the 50/50 ratio is clear;
  the book's 分摊 vocabulary is not defined).
* **OPEN-前方20格** -- 「前方」 is read as clockwise ahead; the book does not
  define a counter-clockwise forward.
* **OPEN-箱庭0步** -- does a sum-0 forced walk of 人偶的箱庭 still count as
  the [主要移动] (closing a later roll)?
* **OPEN-J11回合** -- 「每回合结束时」 does not identify whose turn; the
  「任意需要失去资金或被其他卡[指定]的时刻」 response is also left as written.
* **OPEN-喵梦翻面** -- does using 2 fire pots cancel the face-down flip
  (「可选择使用2个[火罐]」 names a cost and no benefit)?

## Findings

Genuine engine-vs-book discrepancies. Each is a plain failing test in
`rules/tests/tests/spec_card_mujica.rs`. No `#[ignore]`, no allowlist.

* **C-MUJICA-团技能-01** (`band_state2_pay_is_150_only_on_self`) -- book says
  [人偶模式] [支付]/[收取] is 1.5x **on the user's side only**
  (「对应其他玩家的收支不变」). Engine moves 1.5x on **both** sides: on a
  300-rent landing the user pays 450 **and** the owner receives 450. The
  owner should receive 300.
* **C-MUJICA-视线-01** (`look_away_only_moves_counteractors`) -- book targets
  only 「当前回合内对你打出过[反击]的所有玩家」. The counter entry moves the
  immediate counterer only; a normal hand play moves **nobody** (`run` returns
  on its guard), which is why the contract passes on the empty-target case.
* **C-MUJICA-花火-03** (`sparkler_burn_and_last_stun`) -- book says the last
  crystal 「立刻使你获得2层[眩晕]」. Engine leaves the user at 1 stun layer
  after the last crystal is removed.
* **C-MUJICA-欢迎-02** (self-target) -- 「切换任意一名玩家的[人偶模式]」
  includes the user; the engine's prompt only offers the other players.
* **C-MUJICA-欢迎-02** (unsupported mode) (`welcome_no_state2_is_noop`) --
  「若指定了不支持[人偶模式]的玩家则无效果」 is a required no-op. Engine
  toggles a non-Ave-Mujica seat into its legacy 状态2 slot.
* **C-MUJICA-海铃-05** -- 「将此卡与[使用者]拿取的所有乐队技能卡置入弃卡区」:
  taken band skills are detached, not put into a discard pile (engine TODO);
  untested here, recorded as a known shortfall.
