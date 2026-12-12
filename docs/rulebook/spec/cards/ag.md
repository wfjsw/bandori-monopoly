# C-AG -- Afterglow cards, character skills, band skill

Unit 12 owns this file and `rules/tests/tests/spec_card_ag.rs`. Sources, in
precedence order: live sheet (`docs/rulebook/cards.json`, `data/characters.json`
`text`, `data/bands.json` `text`) > `docs/rulebook/rulebook-doc.md`.
Upstream text source for this synchronization:
`/home/monopoly/bangdream-monopoly/Docs/CharacterAndCardLibrary/Afterglow.md`
(origin/main `767a181f`). Quotes below follow that file; implementation observations
remain local.
`rulebook.txt` is not authoritative. TEST-FINDINGS §6 rulings apply unless a
newer sheet text supersedes them (ignore anything marked 旧 / 原).

Scope: all 15 `AG:` cards in `cards.json`, the five Afterglow character skills
(`band == "Afterglow"` in `data/characters.json`), and the Afterglow band skill
in `data/bands.json`.

Clause IDs are `C-AG-<slug>-<n>`. Doc and `rules/tests/tests/spec_card_ag.rs` share
the same IDs. A discrepancy is a plain failing test; a clause that cannot be
tested says why. Ambiguous text gets an `OPEN-*` entry -- meaning is never
invented.

Board indices used below (`data/board.json`, 0-based engine tile index):
CiRCLE 0, 富士见坂 11, 星之鼓动山丘 44, 商店街 46, 羽泽咖啡厅 47, 山吹面包房 48,
银河拉面馆 49, 北泽精肉店 51, 旭汤澡堂 52. 「商店街」 colour / group 10 is tiles
46-49, 51, 52 (商店街 itself is the agent). 「商店街自己拥有的对应的格子（从商店街格子开始数）」
counts owned group-10 deeds walking forward from tile 46.

---

## AG:(兰) 像往常一样  (`as-usual`)

Exclusive to 美竹兰 (`characters.json#美竹兰.exclusiveCards`).

**Quote:**

> （1）此卡可作为[反击]使用。
> （2）受到异常移动效果（包括你的技能）的回合结束前：回到起始地点，并取消所有受到的效果，不进行任何[结算]。

### C-AG-as-usual-01

* **ID:** `C-AG-as-usual-01`
* **Source:** `cards.json#AG:(兰) 像往常一样`
* **Quote:** 「（1）此卡可作为[反击]使用。」
* **Trigger:** a [反击] window in which the card is held.
* **Condition:** the window's subject matches the card's (2) trigger, or the
  window is a generic counteract offer.
* **Effect:** the card may be declared as a counteraction (it is a valid
  `[反击]` responder).
* **Frame:** declaring it moves only the card's zones and whatever (2) does.
* **Rulings & OPEN:** none.
* **Executable:** `card_ag.rs` `as_usual_is_counteractable` (offer-when-held).

### C-AG-as-usual-02

* **ID:** `C-AG-as-usual-02`
* **Source:** `cards.json#AG:(兰) 像往常一样`
* **Quote:** 「（2）受到异常移动效果（包括你的技能）的回合结束前：回到起始地点，并取消所有受到的效果，不进行任何[结算]。」
* **Trigger:** the turn in which the owner received an [异常移动效果]
  (rulebook-doc.md:100: [传送] / [停留] / [晕眩] / [除外] / [强制移动] /
  [强制停下] / 反方向移动 -- including the owner's own skill).
* **Condition:** that turn has not yet ended.
* **Effect:** before turn end the owner returns to 起始地点 and every effect
  they received is cancelled; the return performs no [结算].
* **Frame:** the return target and the cancelled effects' footprints.
* **Rulings & OPEN:** **C-Q68 ruled 2026-12-06:** 起始地点 is the position
  before the abnormal move (the pre-move square), recorded at the turn's first
  abnormal landing (`turn.abnormal_origin`, ABI v125); the turn-start square is
  only a fallback when no origin was recorded. **OPEN-像往常一样-undo**
  (TEST-FINDINGS §6) -- does 「取消所有受到的效果」 undo money already paid?
  「不进行任何结算」 scopes only the return.
* **Executable:** `ran_undo_restores_money_and_the_board`; the real counteraction
  path in `cross_move.rs` `m08_ran_undoes_forced_move`.

---

## AG:ONE OF US  (`one-of-us`)

**Quote:**

> 依次进行以下操作：
> 1. 将此卡放置在场上。
> 2. 选择场上的另一个Afterglow角色，或拥有商店街格子的角色。
> 3. [指定]双方各1块地契，必须优先[指定]商店街格子。
> 被[指定]格子的[结算]收益由双方平分，第三方不参与分钱。先在地契原主人方完成[结算]，之后直接增加被分享方的资金；这次资金增加不受其他任何效果影响。
> 其中一方破产时：将两张被[指定]的地契放置在此卡上，并转移到存活方的游戏区。存活方视为拥有这两张地契。

### C-AG-one-of-us-01

* **ID:** `C-AG-one-of-us-01`
* **Source:** `cards.json#AG:ONE OF US`
* **Quote:** 「1. 将此卡放置在场上。」
* **Trigger:** play from hand.
* **Condition:** --.
* **Effect:** the card enters the user's [场地] (field) and stays there.
* **Frame:** `field:P<user>` (and hand) only.
* **Rulings & OPEN:** none.
* **Executable:** `one_of_us_places_on_field`.

### C-AG-one-of-us-02

* **ID:** `C-AG-one-of-us-02`
* **Source:** `cards.json#AG:ONE OF US`
* **Quote:** 「2. 选择场上的另一个Afterglow角色，或拥有商店街格子的角色。」
* **Trigger:** the same play, after placement.
* **Condition:** another player on the board is an Afterglow character or owns
  a 商店街-colour deed.
* **Effect:** that player is chosen as the partner of the split.
* **Frame:** -- (a designation).
* **Rulings & OPEN:** **OPEN-场上** -- 「场上的」 is undefined (README index).
  「拥有商店街格子」 is read as owning a group-10 deed (商店街 colour).
* **Executable:** documented, not contracted -- 「场上」 is OPEN.

### C-AG-one-of-us-03

* **ID:** `C-AG-one-of-us-03`
* **Source:** `cards.json#AG:ONE OF US`
* **Quote:** 「3. [指定]双方各1块地契，必须优先[指定]商店街格子。」
* **Trigger:** after the partner is chosen.
* **Condition:** each side owns at least one deed.
* **Effect:** one deed per side is designated for the split; 商店街-colour
  deeds must be designated first.
* **Frame:** -- (a designation).
* **Rulings & OPEN:** none beyond the above.
* **Executable:** documented, not contracted.

### C-AG-one-of-us-04

* **ID:** `C-AG-one-of-us-04`
* **Source:** `cards.json#AG:ONE OF US`
* **Quote:** 「被[指定]格子的[结算]收益由双方平分，第三方不参与分钱。先在地契原主人方完成[结算]，之后直接增加被分享方的资金；这次资金增加不受其他任何效果影响。」
* **Trigger:** a [结算] of either designated deed.
* **Condition:** both deeds are still designated.
* **Effect:** the settle's income is split evenly between the two owners; no
  third party takes a share; the original owner's settle completes first, then
  the partner's money rises by their share **directly** (immune to every other
  effect).
* **Frame:** money of the two owners only on the share leg.
* **Rulings & OPEN:** **OPEN-分摊** (undefined). The text now uses [结算]
  rather than the older [触发结算]; **OPEN-触发结算** remains the global stable
  ID. Only the "share goes to the partner as a direct money increase" half is
  determined; the split base is not.
* **Executable:** documented, not contracted -- depends on OPEN-触发结算.

### C-AG-one-of-us-05

* **ID:** `C-AG-one-of-us-05`
* **Source:** `cards.json#AG:ONE OF US`
* **Quote:** 「其中一方破产时：将两张被[指定]的地契放置在此卡上，并转移到存活方的游戏区。存活方视为拥有这两张地契。」
* **Trigger:** bankruptcy of either designated owner.
* **Condition:** both designated deeds still exist.
* **Effect:** both designated deeds move to the surviving side's play area;
  that side is treated as owning them. 「两张」 is unconditional: a designated
  deed sold to a third party moves too.
* **Frame:** `owner:*` of the two deeds, `bfield:*`, `field:P*`.
* **Rulings & OPEN:** C-Q50(b) closed -- both deeds move whatever their
  current owner. 「视为拥有」 is a real owner move (no tile-level deemed-owner
  primitive); C-Q50(a). Depends on C-AG-one-of-us-03's designation surviving.
* **Executable:** `one_of_us_deeds_and_card_follow_the_survivor`,
  `one_of_us_hands_over_a_deed_sold_to_a_third_party`.

---

## AG:Y.O.L.O  (`yolo`)

**Quote:**

> 你的任意[投掷]结果结算前：打出此卡，并[投掷]1d4，使原[投掷]结果增加此次1d4的结果。

### C-AG-yolo-01

* **ID:** `C-AG-yolo-01`
* **Quote:** 「你的任意[投掷]结果结算前：打出此卡，并[投掷]1d4，使原[投掷]结果增加此次1d4的结果。」
* **Trigger:** before any of the user's [投掷] results settles.
* **Condition:** the card is playable at that timing ([反击]-like window).
* **Effect:** the card is played, 1d4 is rolled, and its result is added to the
  original [投掷] result.
* **Frame:** the roll (and whatever the roll then drives) only; the card leaves
  the hand to the discard (non-[持续]).
* **Rulings & OPEN:** sheet HINT (`新卡组卡` C3) is 「你的任意[投掷]」 -- any of
  the user's rolls, not only the move roll. Order against other additive dice
  modifiers is OPEN (TEST-FINDINGS §6 R-4); this contract only pins the +1d4
  total.
* **Executable:** `yolo_adds_1d4`.

---

## AG:刻入天穹傲岸的烈光  (`glory`)

**Quote:**

> [反击]当你[经过]一名角色时：你可以打出此卡，依次进行以下操作：
> 1. 对方[支付]你等于对方最贵格子基础购买价格一半的资金。
> 2. 你[支付]对方等于你最贵格子基础购买价格一半的资金。

### C-AG-glory-01

* **ID:** `C-AG-glory-01`
* **Source:** `cards.json#AG:刻入天穹傲岸的烈光`
* **Quote:** 「[反击]当你[经过]一名角色时：你可以打出此卡，依次进行以下操作：」
* **Trigger:** the user's move [经过]s a tile another character occupies.
* **Condition:** the card is in the user's hand (or offered in the counteract
  window).
* **Effect:** the card may be declared as a [反击] at that timing, then its two
  numbered steps resolve in order.
* **Frame:** declaration alone changes only the card's zones.
* **Rulings & OPEN:** 「经过」 is rulebook-doc.md:91 (X on the move [路径]).
  A teleport's path is only the destination (rulebook-doc.md:94), so a
  mid-route character is not 「经过」.
* **Executable:** `glory_swaps_half_of_dearest_deeds` (includes the offer gate).

### C-AG-glory-02

* **ID:** `C-AG-glory-02`
* **Source:** `cards.json#AG:刻入天穹傲岸的烈光`
* **Quote:** 「1. 对方[支付]你等于对方最贵格子基础购买价格一半的资金。」
* **Trigger:** the same [反击] resolving.
* **Condition:** the passed character owns at least one deed.
* **Effect:** the other player [支付]s the user half of their dearest deed's
  base purchase price. The text says 「一半」 with no rounding rule; this
  contract uses integer division matching the printed half when the price is
  even, and records OPEN otherwise.
* **Frame:** `money:P<user>`, `money:P<other>`.
* **Rulings & OPEN:** **OPEN-半价取整** -- half of an odd 「基础购买价格」 is
  not specified. All printed prices are even today.
* **Executable:** `glory_swaps_half_of_dearest_deeds`.

### C-AG-glory-03

* **ID:** `C-AG-glory-03`
* **Source:** `cards.json#AG:刻入天穹傲岸的烈光`
* **Quote:** 「2. 你[支付]对方等于你最贵格子基础购买价格一半的资金。」
* **Trigger:** immediately after C-AG-glory-02.
* **Condition:** -- (0 if the user owns nothing).
* **Effect:** the user [支付]s the other player half of the user's dearest
  deed's base purchase price.
* **Frame:** same two money slots.
* **Rulings & OPEN:** same rounding OPEN.
* **Executable:** `glory_swaps_half_of_dearest_deeds` (both legs).

---

## AG:即使夕阳落山  (`sunset`)

**Quote:**

> [特]：
> 第100轮次开始前此卡的X为原本X的一半。
> [手]：
> [指定][使用者]拥有的四个有房子的格子和[使用者]以外的所有玩家。将X设为“被[指定]格子的地契价格和建造已有房屋的造价之和”÷“[使用者]以外的[存活]玩家数量”向上取整10。依次进行以下操作：
> 1. 删除所有被[指定]格子上的1栋房；
> 2. 所有被[指定]的玩家[支付][使用者]X资金。

### C-AG-sunset-01

* **ID:** `C-AG-sunset-01`
* **Source:** `cards.json#AG:即使夕阳落山`
* **Quote:** 「第100轮次开始前此卡的X为原本X的一半。」
* **Trigger:** the [特] gate / the X assignment.
* **Condition:** the current round is before round 100.
* **Effect:** X is half of its base value (the halving of the computed X).
* **Frame:** X only.
* **Rulings & OPEN:** the old [限] wording is now [特]; this text sync does
  not reintroduce a play ban. The printed body still modifies the *X value*
  rather than restricting play; `sunset_is_playable` pins that reading.
  「向上取整10」 is read as **round the payment up to a multiple of 10**
  (TEST-FINDINGS §6, 爱心义演 ruling 2026-10-06: 「rounds the *payment* up to
  a multiple of 10」; the same phrase appears in 基础[结算] 7).
* **Executable:** `sunset_demolishes_and_charges` (pins the printed X).

### C-AG-sunset-02

* **ID:** `C-AG-sunset-02`
* **Source:** `cards.json#AG:即使夕阳落山`
* **Quote:** 「[指定][使用者]拥有的四个有房子的格子和[使用者]以外的所有玩家。」
* **Trigger:** the [手] body.
* **Condition:** the user owns four housed deeds.
* **Effect:** those four tiles and every other [存活] player are designated.
* **Frame:** -- (designation).
* **Rulings & OPEN:** 「四个有房子的格子」 -- the text says four; if fewer than
  four are housed the card's designated set is undefined (OPEN-少于四格).
* **Executable:** covered by `sunset_demolishes_and_charges` (4 housed tiles).

### C-AG-sunset-03

* **ID:** `C-AG-sunset-03`
* **Source:** `cards.json#AG:即使夕阳落山`
* **Quote:** 「将X设为“被[指定]格子的地契价格和建造已有房屋的造价之和”÷“[使用者]以外的[存活]玩家数量”向上取整10」
* **Trigger:** the same [手] body, before the demolish / charge.
* **Condition:** designated tiles and the survivor count are known.
* **Effect:** `X = ceil_to_10( (Σ (price + houses×house_cost)) / n_survivors )`,
  then C-AG-sunset-01 may halve it. 「向上取整10」 = round up to a multiple of
  10 (the same reading as 基础[结算] 7's 「半价收费的[结算]（向上取整10）」).
* **Frame:** X only.
* **Rulings & OPEN:** **OPEN-取整顺序** -- is the divide then ceil-to-10, or
  ceil each term first? The clause implements divide then ceil-to-10, then
  the round-100 halving of C-AG-sunset-01 (so the *result* is halved).
* **Executable:** `sunset_demolishes_and_charges` (pins the printed number).

### C-AG-sunset-04

* **ID:** `C-AG-sunset-04`
* **Source:** `cards.json#AG:即使夕阳落山`
* **Quote:** 「1. 删除所有被[指定]格子上的1栋房；」
* **Trigger:** step 1 of the [手] body.
* **Condition:** each designated tile has ≥1 house.
* **Effect:** each designated tile loses exactly 1 house.
* **Frame:** `houses:T*` of the designated tiles.
* **Rulings & OPEN:** none.
* **Executable:** `sunset_demolishes_and_charges`.

### C-AG-sunset-05

* **ID:** `C-AG-sunset-05`
* **Source:** `cards.json#AG:即使夕阳落山`
* **Quote:** 「2. 所有被[指定]的玩家[支付][使用者]X资金。」
* **Trigger:** step 2, after the demolish.
* **Condition:** X is already computed.
* **Effect:** every designated player [支付]s the user X (so each of the other
  [存活] players pays X).
* **Frame:** `money:P*` of the payers and the user.
* **Rulings & OPEN:** [支付] is rulebook-doc.md:60 (A pays B).
* **Executable:** `sunset_demolishes_and_charges`.

---

## AG:商店街的青梅竹马  (`childhood`)

**Quote:**

> 依次进行以下操作：
> 1. [投掷]1d6。
> 2. 根据此次[投掷]结果，[传送]到商店街自己拥有的对应格子（从商店街格子开始数）。若结果大于自己拥有的商店街格子数量，改为[传送]到商店街。
> 此次[传送]视为你的[主要移动]。

### C-AG-childhood-01

* **ID:** `C-AG-childhood-01`
* **Source:** `cards.json#AG:商店街的青梅竹马`
* **Quote:** 「1. [投掷]1d6。2. 根据此次[投掷]结果，[传送]到商店街自己拥有的对应格子（从商店街格子开始数）。」
* **Trigger:** play from hand.
* **Condition:** the user owns ≥1 商店街-colour (group-10) deed.
* **Effect:** roll 1d6 = N; [传送] to the Nth owned group-10 deed counting
  forward from 商店街 (tile 46).
* **Frame:** `pos:P<user>` (and the roll bookkeeping).
* **Rulings & OPEN:** 「从商店街格子开始数」 -- the count includes deeds on and
  after tile 46 walking the board; a deed before 46 wraps. This contract
  arranges deeds after 46 so the count is literal.
* **Executable:** `childhood_teleports_to_nth_shop_tile`.

### C-AG-childhood-02

* **ID:** `C-AG-childhood-02`
* **Source:** `cards.json#AG:商店街的青梅竹马`
* **Quote:** 「若结果大于自己拥有的商店街格子数量，改为[传送]到商店街。」
* **Trigger:** the same play, when the 1d6 exceeds the owned count.
* **Condition:** `roll > n_owned_group10`.
* **Effect:** [传送] to 商店街 (tile 46) itself.
* **Frame:** `pos:P<user>`.
* **Rulings & OPEN:** none.
* **Executable:** `childhood_over_roll_goes_to_shotengai`.

### C-AG-childhood-03

* **ID:** `C-AG-childhood-03`
* **Source:** `cards.json#AG:商店街的青梅竹马`
* **Quote:** 「此次[传送]视为你的[主要移动]。」
* **Trigger:** the same play, as the move is declared.
* **Condition:** --.
* **Effect:** this [传送] counts as the turn's [主要移动] (rulebook-doc.md:86),
  so it consumes the once-per-turn main move and (being a card-driven
  [主要移动]) its settle is whatever the card says -- the card does not say
  「结算」, so it is a no-settle teleport that *is* the main move.
* **Frame:** `turn.main_moved` (bookkeeping) plus the teleport.
* **Rulings & OPEN:** **OPEN-传送主要移动结算** (TEST-FINDINGS §6 item 1) --
  should a teleport that *is* the main move settle like a main-move landing?
  The card text does not say 「结算」; this clause only records the
  「视为你的[主要移动]」 consumption.
* **Executable:** `childhood_is_main_move` (main_move flag / no second move).

---

## AG:回家的路上绕个道  (`detour`)

**Quote:**

> （1）此卡可作为[反击]使用。
> （2）依次进行以下操作：
> 1. 进行1次“Afterglow”式的移动，视为使用1次初始Afterglow角色的[主动]（1）效果。
> 2. 将用于确定下一次移动步数的[投掷]变更为1d6。

### C-AG-detour-01

* **ID:** `C-AG-detour-01`
* **Source:** `cards.json#AG:回家的路上绕个道`
* **Quote:** 「（1）此卡可作为[反击]使用。」
* **Trigger:** a [反击] window.
* **Condition:** the card is held.
* **Effect:** the card may be declared as a counteraction.
* **Frame:** declaration only.
* **Rulings & OPEN:** none.
* **Executable:** documented, not contracted -- (1) prints no trigger X
  (rulebook-doc.md:79 wants 「[反击]X：Y」). `detour_can_be_a_counter` only
  records whether a given window offers the card; it does not assert.

### C-AG-detour-02

* **ID:** `C-AG-detour-02`
* **Source:** `cards.json#AG:回家的路上绕个道`
* **Quote:** 「1. 进行1次“Afterglow”式的移动，视为使用1次初始Afterglow角色的[主动]（1）效果。」
* **Trigger:** the card's body.
* **Condition:** --.
* **Effect:** perform one "Afterglow-style" move, treated as one use of the
  initial Afterglow character's [主动]（1） effect.
* **Frame:** that move's footprints.
* **Rulings & OPEN:** **OPEN-afterglow式移动** -- 「初始Afterglow角色」 is not
  defined. Is it 美竹兰 (the band's lead / first listed), or 「your」 character's
  [主动]（1）, or a generic Afterglow [主动]（1）? The five [主动]（1） skills are
  different moves (backward, teleport-to-actor, parity, ramen-shift, reverse).
  Meaning is not invented; the clause is documented only.
* **Executable:** documented, not contracted (OPEN).

### C-AG-detour-03

* **ID:** `C-AG-detour-03`
* **Source:** `cards.json#AG:回家的路上绕个道`
* **Quote:** 「2. 将用于确定下一次移动步数的[投掷]变更为1d6。」
* **Trigger:** after the (2) move.
* **Condition:** the user's next move roll has not happened.
* **Effect:** that next move roll is 1d6 instead of 1d20.
* **Frame:** the next roll's die size / result.
* **Rulings & OPEN:** 「下一次移动步数」 -- the user's next *move* roll (not
  any roll). Does it survive until the next turn? The text says 「下一次」 with
  no expiry; this contract checks the same-turn next move roll.
* **Executable:** documented, not contracted (depends on OPEN-afterglow式移动 for the (2) move that precedes it).

---

## AG:宣战布告  (`declaration`)

**Quote:**

> [手]：
> [反击][使用者]或[使用者]拥有的格子被其他玩家的卡效果影响时：[指定]那名玩家，依次进行以下操作：
> 1. 被[指定]的玩家[支付][使用者]500资金。
> 2. [使用者]抽1张卡。

### C-AG-declaration-01

* **ID:** `C-AG-declaration-01`
* **Source:** `cards.json#AG:宣战布告`
* **Quote:** 「[反击][使用者]或[使用者]拥有的格子被其他玩家的卡效果影响时：」
* **Trigger:** another player's card effect affects the user or a deed they own.
* **Condition:** the card is in the user's hand.
* **Effect:** a [反击] window offers the card at that timing. (The `[手]` tag
  means the card is a hand card; the body is `[反击]`-timed, so it may be
  played outside 运营.)
* **Frame:** offer only.
* **Rulings & OPEN:** 「被…卡效果影响」 is read as a targeting card effect
  (e.g. 通用:登上武道馆, PPP:抓到了), per the printed example class.
* **Executable:** `declaration_offered_against_targeting_card`.

### C-AG-declaration-02

* **ID:** `C-AG-declaration-02`
* **Source:** `cards.json#AG:宣战布告`
* **Quote:** 「[指定]那名玩家，依次进行以下操作：」
* **Trigger:** the counter resolving.
* **Condition:** --.
* **Effect:** the player whose card caused the trigger is designated; the two
  numbered steps then resolve in order.
* **Frame:** designation.
* **Rulings & OPEN:** none.
* **Executable:** covered by `declaration_pays_500_and_draws` (the payer is that player).

### C-AG-declaration-03

* **ID:** `C-AG-declaration-03`
* **Source:** `cards.json#AG:宣战布告`
* **Quote:** 「1. 被[指定]的玩家[支付][使用者]500资金。2. [使用者]抽1张卡。」
* **Trigger:** the same counter, after designation.
* **Condition:** --.
* **Effect:** the designated player [支付]s the user exactly 500, and the user
  draws exactly 1 card, in that order.
* **Frame:** `money:P<designated>`, `money:P<user>`, `hand/draw/discard:P<user>`.
* **Rulings & OPEN:** none.
* **Executable:** `declaration_pays_500_and_draws`.

---

## AG:无论是何种颜色的夕阳  (`colors`)

**Quote:**

> [投掷]1d6，根据结果获得对应效果。若结果严格大于6，从1开始重新计数。
> - 结果为1：立刻获得1500资金。
> - 结果为2：从弃卡区中选择1张卡，放置到抽卡区顶部。
> - 结果为3：抽1张卡。
> - 结果为4：选择补满[火罐]，或获得2000资金。
> - 结果为5：从弃卡区中选择1张卡，加入手牌。
> - 结果为6：选择结果1至5对应效果中的3个效果触发。

### C-AG-colors-01

* **ID:** `C-AG-colors-01`
* **Source:** `cards.json#AG:无论是何种颜色的夕阳`
* **Quote:** 「[投掷]1d6，根据结果获得对应效果。若结果严格大于6，从1开始重新计数。」
* **Trigger:** play from hand.
* **Condition:** --.
* **Effect:** roll 1d6 (wrapping values >6 back through 1..6) and apply the
  matching numbered effect (C-AG-colors-02..07).
* **Frame:** the chosen effect's footprints only.
* **Rulings & OPEN:** the wrap rule only matters if the die can exceed 6; a
  plain 1d6 cannot. The clause still records it.
* **Executable:** documented, not contracted (the wrap only matters for dice > 6).

### C-AG-colors-02

* **ID:** `C-AG-colors-02`
* **Source:** `cards.json#AG:无论是何种颜色的夕阳`
* **Quote:** 「- 结果为1：立刻获得1500资金。」
* **Trigger:** roll = 1.
* **Condition:** --.
* **Effect:** the user [获得]s exactly 1500 (rulebook-doc.md:58, print money).
* **Frame:** `money:P<user>` only.
* **Rulings & OPEN:** none.
* **Executable:** `colors_1_gains_1500`.

### C-AG-colors-03

* **ID:** `C-AG-colors-03`
* **Source:** `cards.json#AG:无论是何种颜色的夕阳`
* **Quote:** 「- 结果为2：从弃卡区中选择1张卡，放置到抽卡区顶部。」
* **Trigger:** roll = 2.
* **Condition:** the user's discard is non-empty.
* **Effect:** one chosen discard card moves to the top of the draw pile.
* **Frame:** `discard:P<user>`, `draw:P<user>`.
* **Rulings & OPEN:** the choice target is player-chosen; the contract pins
  "one card left the discard and is now the draw top".
* **Executable:** documented, not contracted (choice target is player-picked; needs a discard pick prompt).

### C-AG-colors-04

* **ID:** `C-AG-colors-04`
* **Source:** `cards.json#AG:无论是何种颜色的夕阳`
* **Quote:** 「- 结果为3：抽1张卡。」
* **Trigger:** roll = 3.
* **Condition:** --.
* **Effect:** the user draws exactly 1 card.
* **Frame:** `hand/draw/discard:P<user>`.
* **Rulings & OPEN:** none.
* **Executable:** `colors_3_draws_one`.

### C-AG-colors-05

* **ID:** `C-AG-colors-05`
* **Source:** `cards.json#AG:无论是何种颜色的夕阳`
* **Quote:** 「- 结果为4：选择补满[火罐]，或获得2000资金。」
* **Trigger:** roll = 4.
* **Condition:** --.
* **Effect:** the user chooses either 「补满[火罐]」 (fire pots to the cap) or
  [获得] 2000.
* **Frame:** `state:P<user>:fire` or `money:P<user>`.
* **Rulings & OPEN:** 「补满[火罐]」 = refills to the pot cap (rulebook-doc.md
  专有名词 2: 「持有的火罐数量不能超过持有上限」). Which pot (character skill
  vs other) is not spelled out; the contract takes the player's fire counter.
* **Executable:** `colors_4_takes_2000` (the 2000 branch).

### C-AG-colors-06

* **ID:** `C-AG-colors-06`
* **Source:** `cards.json#AG:无论是何种颜色的夕阳`
* **Quote:** 「- 结果为5：从弃卡区中选择1张卡，加入手牌。」
* **Trigger:** roll = 5.
* **Condition:** discard non-empty.
* **Effect:** one discard card moves to the hand.
* **Frame:** `hand/discard:P<user>`.
* **Rulings & OPEN:** none.
* **Executable:** documented, not contracted (choice target is player-picked).

### C-AG-colors-07

* **ID:** `C-AG-colors-07`
* **Source:** `cards.json#AG:无论是何种颜色的夕阳`
* **Quote:** 「- 结果为6：选择结果1至5对应效果中的3个效果触发。」
* **Trigger:** roll = 6.
* **Condition:** --.
* **Effect:** three of the five effects (results 1..5) are chosen and trigger.
* **Frame:** the union of the three effects' footprints.
* **Rulings & OPEN:** 「选择结果1至5对应效果中的3个效果」 is 3 **distinct**
  effects drawn from {1,2,3,4,5} -- 「3个效果」 names three effects, not one
  effect three times. The multiselect enforces this (one checkbox per effect).
  The three trigger in **ascending face order** (1 before 2 before …): the text
  specifies no order and a single multiselect has none, so ascending is the
  deterministic reading. Still not contracted (multi-effect sequencing).
* **Executable:** documented, not contracted.

---

## AG:朝同一片天空迈进  (`sky`)

**Quote:**

> 开局时抽到此卡，将此卡洗回。
> [反击]抽出此卡时，立刻打出，并根据你的手牌数进行对应操作：
> - 手牌数至少为3：获得手牌数×600的资金。
> - 手牌数小于3：抽1张卡。

### C-AG-sky-01

* **ID:** `C-AG-sky-01`
* **Source:** `cards.json#AG:朝同一片天空迈进`
* **Quote:** 「[反击]抽出此卡时，立刻打出，并根据你的手牌数进行对应操作：」
* **Trigger:** the card is drawn.
* **Condition:** --.
* **Effect:** the card is played immediately as a [反击] at that timing (it
  does not sit in the hand), then the hand-count branch is selected.
* **Frame:** the card's zones + C-AG-sky-02/03.
* **Rulings & OPEN:** 「抽出」 = the draw that put it into the hand (not a
  later optional play).
* **Executable:** `sky_pays_hand_times_600` / `sky_draws_when_hand_below_3`.

### C-AG-sky-02

* **ID:** `C-AG-sky-02`
* **Source:** `cards.json#AG:朝同一片天空迈进`
* **Quote:** 「- 手牌数至少为3：获得手牌数×600的资金。」
* **Trigger:** the auto-play resolving.
* **Condition:** hand size (counting the drawn card) ≥ 3.
* **Effect:** the user [获得]s `hand_len * 600`.
* **Frame:** `money:P<user>`.
* **Rulings & OPEN:** 「手牌数」 at the moment of the effect. The card is
  「立刻打出」 (C-AG-sky-01), so it is no longer in the hand when the body
  runs; 手牌数 is the remaining hand (rb setup: 3 other cards → 3×600).
* **Executable:** `sky_pays_hand_times_600`.

### C-AG-sky-03

* **ID:** `C-AG-sky-03`
* **Source:** `cards.json#AG:朝同一片天空迈进`
* **Quote:** 「- 手牌数小于3：抽1张卡。」
* **Trigger:** the same auto-play.
* **Condition:** hand size < 3.
* **Effect:** draw exactly 1 card.
* **Frame:** `hand/draw/discard:P<user>`.
* **Rulings & OPEN:** none.
* **Executable:** `sky_draws_when_hand_below_3`.

### C-AG-sky-04

* **ID:** `C-AG-sky-04`
* **Source:** `cards.json#AG:朝同一片天空迈进`
* **Quote:** 「开局时抽到此卡，将此卡洗回。」
* **Trigger:** the opening deal.
* **Condition:** the card is among the opening hand.
* **Effect:** it is shuffled back into the deck instead of staying in the
  opening hand (and therefore does not auto-fire at 开局).
* **Frame:** the opening piles.
* **Rulings & OPEN:** 「洗回」 destination (draw pile vs whole deck) is not
  spelled out.
* **Executable:** `sky_opening_draw_is_shuffled_back` -- the harness's
  `with_opening_draw` runs `clean()` after the deal, which empties every
  hand and pile, so the test can only assert the card is not kept in an
  opening hand. A pre-clean zone check needs a Table seam the framework
  does not expose (`new_with_draw` is private).

---

## AG:绯红之魂  (`soul`)

**Quote:**

> [手]：
> 依次进行以下操作：
> 1. 将此卡放置在[使用者]的[场地]。
> 2. 选择[消耗]1到5次500资金，并在此卡上放置对应数量的[奇迹水晶]。
> [持续]：
> （1）[反击][拥有者]因导致的[消耗]或[支付]时：可选择使用此卡的1个[奇迹水晶]，使此次[消耗]或[支付]金额减少1000，最少为0。若此次为[支付]，被[支付]玩家[获得]500资金。
> （2）[拥有者]使用自己原有的[主动]（1）技能时：移除此卡的1个[奇迹水晶]。
> （3）此卡上不再拥有[奇迹水晶]时：将此卡放入[使用者]弃卡区。

### C-AG-soul-01

* **ID:** `C-AG-soul-01`
* **Source:** `cards.json#AG:绯红之魂`
* **Quote:** 「1. 将此卡放置在[使用者]的[场地]。2. 选择[消耗]1到5次500资金，并在此卡上放置对应数量的[奇迹水晶]。」
* **Trigger:** the [手] play from 运营.
* **Condition:** the user can pay `k * 500` for some `k ∈ 1..=5`.
* **Effect:** the card is placed on the user's field; the user [消耗]s `k*500`
  and the card receives `k` [奇迹水晶].
* **Frame:** `field:P<user>`, `crystals:P<user>:…`, `money:P<user>`, card zones.
* **Rulings & OPEN:** 「选择[消耗]1到5次500资金」 -- k is chosen; the money is
  k separate 500 [消耗]s (delete money, rulebook-doc.md:59), summed k*500.
* **Executable:** `soul_places_and_loads_crystals`.

### C-AG-soul-02

* **ID:** `C-AG-soul-02`
* **Source:** `cards.json#AG:绯红之魂`
* **Quote:** 「（1）[反击][拥有者]因导致的[消耗]或[支付]时：可选择使用此卡的1个[奇迹水晶]，使此次[消耗]或[支付]金额减少1000，最少为0。若此次为[支付]，被[支付]玩家[获得]500资金。」
* **Trigger:** the owner's [消耗] or [支付] (a counteract window).
* **Condition:** the card holds ≥1 crystal; the owner chooses to use one.
* **Effect:** one crystal is removed; the amount falls by 1000 (floor 0); if
  it was a [支付], the payee [获得]s 500.
* **Frame:** `crystals`, the money legs, `money:P<payee>` if any.
* **Rulings & OPEN:** the quote reads 「因导致的」 -- truncated (「因…导致的」).
  The clause covers the determined part: a [消耗] or [支付] of the owner.
  「最少为0」 floors the *amount*, not the transfer.
* **Executable:** `soul_last_crystal_reduces_pay_and_leaves` (the last-crystal [支付] case).

### C-AG-soul-03

* **ID:** `C-AG-soul-03`
* **Source:** `cards.json#AG:绯红之魂`
* **Quote:** 「（2）[拥有者]使用自己原有的[主动]（1）技能时：移除此卡的1个[奇迹水晶]。」
* **Trigger:** the owner activates their original [主动]（1） skill.
* **Condition:** the card holds ≥1 crystal.
* **Effect:** exactly one crystal is removed.
* **Frame:** `crystals` on the card.
* **Rulings & OPEN:** 「自己原有的[主动]（1）技能」 = the owner's character
  skill, not a card. This is category-local renumbering of the old character
  (2), not a change to the executable identity.
* **Executable:** documented, not contracted -- needs a character-skill activation on a soul
  owner; see `soul_skill2_spends_a_crystal`.

### C-AG-soul-04

* **ID:** `C-AG-soul-04`
* **Source:** `cards.json#AG:绯红之魂`
* **Quote:** 「（3）此卡上不再拥有[奇迹水晶]时：将此卡放入[使用者]弃卡区。」
* **Trigger:** the crystal count reaches 0 (however).
* **Condition:** the card was on the field.
* **Effect:** the card moves to the user's discard (弃卡区).
* **Frame:** `field:P<user>`, `discard:P<user>`.
* **Rulings & OPEN:** 「[使用者]弃卡区」 is the user's discard pile
  (rulebook-doc.md:126). The clause fires as soon as the count hits 0 (the
  same reading as 该清CP了's on-card counter, TEST-FINDINGS §6).
* **Executable:** `soul_last_crystal_reduces_pay_and_leaves`.

---

## AG:（巴）商店街的救世主  (`savior`)

Exclusive to 宇田川巴.

**Quote:**

> [反击]符合下列任一时机时，你可以打出此卡，进行该时机对应的操作：
> - 其他玩家抵押商店街地契时：你立刻支付常规收购价一半的资金，从该玩家处收购该地契。
> - 你抵押商店街地契时：你额外获得1份抵押收益，并将该地契翻回。

### C-AG-savior-01

* **ID:** `C-AG-savior-01`
* **Source:** `cards.json#AG:（巴）商店街的救世主`
* **Quote:** 「- 其他玩家抵押商店街地契时：你立刻支付常规收购价一半的资金，从该玩家处收购该地契。」
* **Trigger:** another player mortgages a 商店街-colour deed.
* **Condition:** the card is held by 宇田川巴 (or offered as a counter).
* **Effect:** the card may be played; the user immediately pays half the
  「常规收购价」 and acquires that deed from the mortgager.
* **Frame:** `money:P*`, `owner:T<tile>`, `mortgaged:T<tile>`, card zones.
* **Rulings & OPEN:** C-Q4(4a) ruled 「常规收购价」 to the ordinary
  forced-acquisition price (`force_price_native` = `2 * (price + houses *
  house)`); half is the land price plus the standing houses (for a bare deed
  only, that equals the 「地契购买价格」). 「商店街地契」 = a group-10 deed.
  Whether the acquired deed stays mortgaged is
  OPEN in the book; §6 item 13 records the engine un-mortgages (the book has
  no 「仍为抵押状态」, unlike 强制购买). The contract pins the money and the
  ownership transfer only.
* **Executable:** documented, not contracted (mortgage-counter + acquisition; §6 item 13 ruling).

### C-AG-savior-02

* **ID:** `C-AG-savior-02`
* **Source:** `cards.json#AG:（巴）商店街的救世主`
* **Quote:** 「- 你抵押商店街地契时：你额外获得1份抵押收益，并将该地契翻回。」
* **Trigger:** the user mortgages a 商店街-colour deed.
* **Condition:** the card is held.
* **Effect:** the user may play it; they receive one extra mortgage payout
  (the normal 50% of the purchase price, rulebook-doc.md:129) and the deed is
  turned face-up (un-mortgaged / 「翻回」).
* **Frame:** `money:P<user>`, `mortgaged:T<tile>`, card zones.
* **Rulings & OPEN:** 「额外获得1份抵押收益」 = +50% of the purchase price on
  top of the normal mortgage payout (so 100% of price total). 「翻回」 is the
  book's face-down-mortgage convention (rulebook-doc.md:131).
* **Executable:** documented, not contracted (「额外一份抵押收益」 + 「翻回」).

---

## AG:（摩卡）0.5倍速  (`half-speed`)

Exclusive to 青叶摩卡.

**Quote:**

> （1）将此卡放置在场上，并获得3个[奇迹水晶]。你的回合结束时，移除1个[奇迹水晶]。[奇迹水晶]为0时，将此卡放入弃卡区。
> （2）此卡在场时，用于确定你的移动步数的[投掷]的最终结果除以2，向上取整；你的所有资金[支付]与[消耗]减半。

### C-AG-half-speed-01

* **ID:** `C-AG-half-speed-01`
* **Source:** `cards.json#AG:（摩卡）0.5倍速`
* **Quote:** 「（1）将此卡放置在场上，并获得3个[奇迹水晶]。」
* **Trigger:** play from hand.
* **Condition:** --.
* **Effect:** the card is placed on the field with exactly 3 [奇迹水晶].
* **Frame:** `field:P<user>`, `crystals:P<user>:…`, card zones.
* **Rulings & OPEN:** none.
* **Executable:** `half_speed_places_with_three_crystals`.

### C-AG-half-speed-02

* **ID:** `C-AG-half-speed-02`
* **Source:** `cards.json#AG:（摩卡）0.5倍速`
* **Quote:** 「你的回合结束时，移除1个[奇迹水晶]。[奇迹水晶]为0时，将此卡放入弃卡区。」
* **Trigger:** the owner's turn end.
* **Condition:** the card is on the field.
* **Effect:** exactly one crystal is removed; at 0 the card enters the discard.
* **Frame:** `crystals`, `field:P<user>`, `discard:P<user>`.
* **Rulings & OPEN:** none.
* **Executable:** `half_speed_drains_one_crystal_per_turn_end`.

### C-AG-half-speed-03

* **ID:** `C-AG-half-speed-03`
* **Source:** `cards.json#AG:（摩卡）0.5倍速`
* **Quote:** 「（2）此卡在场时，用于确定你的移动步数的[投掷]的最终结果除以2，向上取整；」
* **Trigger:** the settle of a [投掷] used to determine the owner's movement
  steps, while the card is on the field.
* **Condition:** --.
* **Effect:** the final [投掷] result is `ceil(roll / 2)`.
* **Frame:** the move distance / `pos`.
* **Rulings & OPEN:** 「最终结果」 is after additive modifiers; ceil is the
  standard 「向上取整」. Applies only to [投掷] used to determine movement
  steps, not to every card die.
* **Executable:** `half_speed_halves_the_move_roll`.

### C-AG-half-speed-04

* **ID:** `C-AG-half-speed-04`
* **Source:** `cards.json#AG:（摩卡）0.5倍速`
* **Quote:** 「你的所有资金[支付]与[消耗]减半。」
* **Trigger:** any [支付] / [消耗] of the owner while the card is on the field.
* **Condition:** --.
* **Effect:** the amount is halved (the text says 减半 with no rounding rule).
* **Frame:** the money leg.
* **Rulings & OPEN:** **OPEN-减半取整** -- odd amounts: round down, up, or
  nearest? Same OPEN as other halvings. Order against other multipliers is
  OPEN (TEST-FINDINGS §6 R-1).
* **Executable:** `half_speed_halves_a_spend` (even amounts).

---

## AG:（绯玛丽）如果并非没问题  (`not-ok`)

Exclusive to 上原绯玛丽.

**Quote:**

> [反击]你的一次[投掷]结果小于6时：你可以打出此卡，使此次[投掷]结果增加1。

### C-AG-not-ok-01

* **ID:** `C-AG-not-ok-01`
* **Source:** `cards.json#AG:（绯玛丽）如果并非没问题`
* **Quote:** 「[反击]你的一次[投掷]结果小于6时：你可以打出此卡，使此次[投掷]结果增加1。」
* **Trigger:** one of the user's [投掷] results is less than 6.
* **Condition:** the card is held (counteract window).
* **Effect:** the result becomes `result + 1`.
* **Frame:** the roll result (and whatever it drives).
* **Rulings & OPEN:** 「一次[投掷]」 is any one of the user's rolls, not only
  the movement roll; the card modifies that roll's result.
* **Executable:** `not_ok_bumps_a_low_roll`.

---

## AG:（鸫）微小的『能做到』的事  (`tiny-can`)

Exclusive to 羽泽鸫.

**Quote:**

> 打出此卡时，选择以下一个效果发动：
> （1）[反击]时机合适时：使任意结果只有数字区间的效果以理论最大值或最小值结算。除@Tsugu ycm以外，无法直接改变骰子点数。例如：可以对“Y.O.L.O”生效，但无法对“无论是何种颜色的夕阳”生效。
> （2）视为打出1张@Tsugu ycm。

### C-AG-tiny-can-01

* **ID:** `C-AG-tiny-can-01`
* **Source:** `cards.json#AG:（鸫）微小的『能做到』的事`
* **Quote:** 「打出此卡时，选择以下一个效果发动：」
* **Trigger:** play from hand.
* **Condition:** --.
* **Effect:** exactly one of (1) / (2) is chosen and activated.
* **Frame:** the chosen branch only.
* **Rulings & OPEN:** none on the choice itself.
* **Executable:** `tiny_can_offers_a_choice` (two options).

### C-AG-tiny-can-02

* **ID:** `C-AG-tiny-can-02`
* **Source:** `cards.json#AG:（鸫）微小的『能做到』的事`
* **Quote:** 「（1）[反击]时机合适时：使任意结果只有数字区间的效果以理论最大值或最小值结算。除@Tsugu ycm以外，无法直接改变骰子点数。例如：可以对“Y.O.L.O”生效，但无法对“无论是何种颜色的夕阳”生效。」
* **Trigger:** as a [反击], when another effect would roll a numeric interval.
* **Condition:** the effect's result is a pure number-interval; the example
  determines that Y.O.L.O qualifies and 无论是何种颜色的夕阳 does not.
* **Effect:** that interval resolves at its theoretical max or min (the
  player's choice of which).
* **Frame:** the interval result only.
* **Rulings & OPEN:** **OPEN-@Tsugu** -- 「除@Tsugu ycm以外」 is a garbled
  sheet mention; the example (「可以对“Y.O.L.O”生效，但无法对“无论是何种颜色的夕阳”生效」)
  is the determined part. "Directly changing a die face" is forbidden except
  for that (undefined) exception.
* **Executable:** documented, not contracted (needs a second card's interval in the same window).

### C-AG-tiny-can-03

* **ID:** `C-AG-tiny-can-03`
* **Source:** `cards.json#AG:（鸫）微小的『能做到』的事`
* **Quote:** 「（2）视为打出1张@Tsugu ycm。」
* **Trigger:** the same play, branch (2).
* **Condition:** --.
* **Effect:** treated as playing one 「@Tsugu ycm」.
* **Frame:** --.
* **Rulings & OPEN:** **OPEN-@Tsugu-ycm** -- 「@Tsugu ycm」 is not a card name in
  `cards.json` (it looks like a Discord mention left in the sheet). Meaning is
  not invented; the clause is documented only.
* **Executable:** documented, not contracted (OPEN).

---

## Character skills (band = Afterglow)

### Shared character API usage

**Quote:**

> - The original character ability （2） is [主动]（1） after category-local
>   numbering. All five recharge abilities refer to that category-qualified
>   ability, including when a different Afterglow character's ability is used.
> - Keep the initial one [火罐], cap of one, recharge counter, and ability-use
>   history in shared authoritative character/source state, not duplicated
>   across effect scripts. Four-turn counting/reset details must be authored;
>   do not silently count every player's turn or invent a repeated-grant rule.
> - Validate activation timing, resource availability and the relevant movement
>   state on the server. Select inputs at the relevant step's beginning and
>   revalidate before applying changes.
> - CTC-06 resource operations, CTC-08 movement extensions and CTC-14 scheduling/
>   history operations below are proposed requirements, not callable methods.
> - Existing asynchronous calls return admission separately from completion.
>   Use the parent-effect overload during effect resolution and handle rejection
>   and completion exactly once. Do not substitute raw position writes for a
>   coordinated movement operation.
> - Validation: API signatures/source inspected; Unity/runtime checks Not Run.

Every Afterglow character shares [资源] and [自动]（1）. Per-character [主动]（1）
(and [主动]（2） for 宇田川巴) follow.

### 美竹兰 — 叛逆的红挑染

**Quote:**

> Band: Afterglow. Color: `#EE0022`.
> [资源]：
> （1）[火罐]：初始1，上限1。
> [自动]：
> （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
> [主动]：
> （1）自己进行用于确定本次移动步数的[投掷]前：可使用1个[火罐]，选择本次移动反向。因该技能的效果反向移动[经过]CiRCLE时，不获得[CiRCLE奖励]。

### C-AG-firepot-01  (shared resource and [自动]（1） of all five)

* **ID:** `C-AG-firepot-01`
* **Source:** `characters.json#美竹兰` (identical text on 青叶摩卡, 上原绯玛丽,
  宇田川巴, 羽泽鸫)
* **Quote:** 「（1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。」
* **Trigger:** turn boundaries of the skill owner.
* **Condition:** the owner has not used any Afterglow character's [主动]（1）
  skill for four of their turns.
* **Effect:** the owner gains one [火罐]; the cap is 1 and the start is 1
  (rulebook-doc.md 专有名词 2: the held count never exceeds the cap).
* **Frame:** `state:P<owner>:fire`.
* **Rulings & OPEN:** **OPEN-每三回合** (stable historical ID; the text now says
  每四回合) -- is the counter per the owner's turns (this contract) or any four
  game turns? 「Afterglow角色的[主动]（1）技能」 includes *any* Afterglow
  character's [主动]（1）, not just one's own.
* **Executable:** `firepot_starts_at_one_with_cap_one` + (documented) the
  four-turn refill.

### C-AG-ran-02  (美竹兰 叛逆的红挑染 [主动]（1）)

* **ID:** `C-AG-ran-02`
* **Source:** `characters.json#美竹兰`
* **Quote:** 「（1）自己进行用于确定本次移动步数的[投掷]前：可使用1个[火罐]，选择本次移动反向。因该技能的效果反向移动[经过]CiRCLE时，不获得[CiRCLE奖励]。」
* **Trigger:** before the owner's [投掷] used to determine this movement's steps.
* **Condition:** the owner holds 1 [火罐].
* **Effect:** spending one [火罐] makes the move go backward; while moving
  backward, [经过] CiRCLE grants no [CiRCLE奖励].
* **Frame:** `state:P<owner>:fire`, the move direction, `money`/hand of the
  CiRCLE reward.
* **Rulings & OPEN:** 「反向」 = counter-clockwise / opposite the normal
  clockwise main move (rulebook-doc.md:132).
* **Executable:** `ran_skill_moves_backward`.

### 青叶摩卡 — 我行我素

**Quote:**

> Band: Afterglow. Color: `#00CCAA`.
> [资源]：
> （1）[火罐]：初始1，上限1。
> [自动]：
> （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
> [主动]：
> （1）其他玩家使用角色技能或打出手牌时：自己可使用1个[火罐]，[传送]到那名玩家所在的格子。此次[传送]不触发[结算]，且[传送]本身不引发其他被动效果（如玩家[重叠]）。

### C-AG-moca-02  (青叶摩卡 我行我素 [主动]（1）)

* **ID:** `C-AG-moca-02`
* **Source:** `characters.json#青叶摩卡`
* **Quote:** 「（1）其他玩家使用角色技能或打出手牌时：自己可使用1个[火罐]，[传送]到那名玩家所在的格子。此次[传送]不触发[结算]，且[传送]本身不引发其他被动效果（如玩家[重叠]）。」
* **Trigger:** another player uses a character skill or plays a hand card.
* **Condition:** the owner holds 1 [火罐].
* **Effect:** spending one [火罐] [传送]s the owner to that player's tile,
  with no [结算] and no further passive effects (e.g. no [重叠]).
* **Frame:** `pos:P<owner>`, `state:P<owner>:fire`.
* **Rulings & OPEN:** **OPEN-2次cd** is **moot**: the old two-use cooldown text
  was deleted. The new text has no 「2次使用cd」 clause; the sheet's old `simple`
  note (「对同一个人用过一次后，Ta 接下来的 2 次不再问你」) is historical only.
  The contract pins only the teleport and the fire spend.
* **Executable:** `moca_skill_teleports_to_the_actor`.

### 宇田川巴 — 豚骨酱油拉面大姐

**Quote:**

> Band: Afterglow. Color: `#BB0033`.
> [资源]：
> （1）[火罐]：初始1，上限1。
> [自动]：
> （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
> [主动]：
> （1）自己的移动阶段开始前，若自己不位于“银河拉面馆”：可使用1个[火罐]，依次进行以下操作：
> 1. 使此次移动的起点向[绝对距离]“银河拉面馆”更近的方向移动10格。
> 2. 若上述操作使起点向前移动并超过“银河拉面馆”，自己补充1个[火罐]。
> （2）自己位于“银河拉面馆”时：可选择[停留]1回合，并获得一个[巴]状态。
> [巴]状态：无法使用[主动]（2）效果，经过CiRCLE时移除。

### C-AG-tomoe-02  (宇田川巴 豚骨酱油拉面大姐 [主动]（1） step 1)

* **ID:** `C-AG-tomoe-02`
* **Source:** `characters.json#宇田川巴`
* **Quote:** 「（1）自己的移动阶段开始前，若自己不位于“银河拉面馆”：可使用1个[火罐]，依次进行以下操作：1. 使此次移动的起点向[绝对距离]“银河拉面馆”更近的方向移动10格。」
* **Trigger:** before the owner's move phase starts.
* **Condition:** the owner holds 1 [火罐] and is not on 银河拉面馆.
* **Effect:** spending one moves the *start point* 10 tiles in the direction
  that is absolutely closer to 银河拉面馆 (tile 49).
* **Frame:** the move start (and then the path from there).
* **Rulings & OPEN:** 「向[绝对距离]…更近的方向」 -- the direction whose 10-tile
  step lands closer in absolute board distance to tile 49.
* **Executable:** documented, not contracted (start-shift needs the move-plan seam).

### C-AG-tomoe-03  (宇田川巴 豚骨酱油拉面大姐 [主动]（1） step 2)

* **ID:** `C-AG-tomoe-03`
* **Source:** `characters.json#宇田川巴`
* **Quote:** 「2. 若上述操作使起点向前移动并超过“银河拉面馆”，自己补充1个[火罐]。」
* **Trigger:** after C-AG-tomoe-02's shift.
* **Condition:** the shift moved the start **forward** and past 银河拉面馆.
* **Effect:** the owner gains one [火罐] back (refund).
* **Frame:** `state:P<owner>:fire`.
* **Rulings & OPEN:** 「向前」 = the normal clockwise direction. 「超过了」 is
  strict overshoot, not landing on it.
* **Executable:** documented, not contracted (overshoot depends on the start-shift).

### C-AG-tomoe-04  (宇田川巴 豚骨酱油拉面大姐 [主动]（2）)

* **ID:** `C-AG-tomoe-04`
* **Source:** `characters.json#宇田川巴`
* **Quote:** 「（2）自己位于“银河拉面馆”时：可选择[停留]1回合，并获得一个[巴]状态。[巴]状态：无法使用[主动]（2）效果，经过CiRCLE时移除。」
* **Trigger:** the owner is on 银河拉面馆 at the move-phase gate.
* **Condition:** --.
* **Effect:** the owner may [停留] for one turn and gain a [巴] status; while
  that status is present, [主动]（2） cannot be used, and it is removed when
  passing CiRCLE.
* **Frame:** `state:P<owner>:stay` if chosen.
* **Rulings & OPEN:** **OPEN-每圈** -- the new text uses the [巴] status and
  removal on passing CiRCLE, rather than the old 「每圈限一次」 wording. The
  status lifecycle is the authored gate; the harness has no lap counter, so
  the contract pins the stay-once offer only.
* **Executable:** documented, not contracted (the [巴] status lifecycle needs a lap/pass-CiRCLE seam).

### 上原绯玛丽 — 大家一起迈出新的一步

**Quote:**

> Band: Afterglow. Color: `#FF9999`.
> [资源]：
> （1）[火罐]：初始1，上限1。
> [自动]：
> （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
> [主动]：
> （1）自己的移动阶段前：可使用1个[火罐]，选择此次移动仅在格子序号为单数的格子上进行，或仅在格子序号为双数的格子上进行。

### C-AG-himari-02  (上原绯玛丽 大家一起迈出新的一步 [主动]（1）)

* **ID:** `C-AG-himari-02`
* **Source:** `characters.json#上原绯玛丽`
* **Quote:** 「（1）自己的移动阶段前：可使用1个[火罐]，选择此次移动仅在格子序号为单数的格子上进行，或仅在格子序号为双数的格子上进行。」
* **Trigger:** before the owner's move phase.
* **Condition:** the owner holds 1 [火罐].
* **Effect:** spending one designates the move as only odd-numbered (or only
  even-numbered) tiles.
* **Frame:** the move path / landing.
* **Rulings & OPEN:** 「格子序号为单数/双数」 -- tile *index* parity
  (data/board.json `index`, 1-based) is the natural reading. Only odd or only
  even landings.
* **Executable:** documented, not contracted (parity landings need a full path rewrite).

### 羽泽鸫 — 伟大的平凡

**Quote:**

> Band: Afterglow. Color: `#FFEE88`.
> [资源]：
> （1）[火罐]：初始1，上限1。
> [自动]：
> （1）自己每四回合没有使用Afterglow角色的[主动]（1）技能时：获得1个[火罐]。
> [主动]：
> （1）自己进行[主要移动]时：可使用1个[火罐]，使本次移动反向。若如此做，在自己的下回合开始时进行1次双倍[投掷]的移动。
> 因该技能的效果反向移动[经过]CiRCLE时，不获得[CiRCLE奖励]。

### C-AG-tsuzushi-02  (羽泽鸫 伟大的平凡 [主动]（1）)

* **ID:** `C-AG-tsuzushi-02`
* **Source:** `characters.json#羽泽鸫`
* **Quote:** 「（1）自己进行[主要移动]时：可使用1个[火罐]，使本次移动反向。若如此做，在自己的下回合开始时进行1次双倍[投掷]的移动。因该技能的效果反向移动[经过]CiRCLE时，不获得[CiRCLE奖励]。」
* **Trigger:** the owner's [主要移动].
* **Condition:** the owner holds 1 [火罐].
* **Effect:** using one [火罐] reverses the move; then at the owner's next
  turn start they perform one move with double [投掷]. A backward pass of
  CiRCLE grants no [CiRCLE奖励].
* **Frame:** `state:P<owner>:fire`, the move direction, next-turn `pos`/money.
* **Rulings & OPEN:** 「双倍[投掷]的移动」 = roll 1d20 and move twice the face
  (the simple column says 「掷 1d20，走 2 倍的格数并结算」). The extra move
  *does* settle per the simple column. The upstream text preserves the
  double-roll wording; it does not silently change the dice implementation.
* **Executable:** documented, not contracted (next-turn double move spans a turn boundary).

---

## Band skill: Afterglow — 商店街的宠儿  (`band`)

**Quote:**

> [自动]：
> （1）购买商店街的格子或价值小于等于1200的格子时：免费在该格子加盖1栋房屋。

### C-AG-band-01

* **ID:** `C-AG-band-01`
* **Source:** `data/bands.json#Afterglow`
* **Quote:** 「（1）购买商店街的格子或价值小于等于1200的格子时：免费在该格子加盖1栋房屋。」
* **Trigger:** the owner buys a deed (「购买」, rulebook-doc.md:155 / the buy
  action).
* **Condition:** the tile is a 商店街-colour (group-10) deed, **or** its
  purchase price ≤ 1200.
* **Effect:** one house is added on that tile, free (no house cost).
* **Frame:** `houses:T<tile>`, `owner:T<tile>`, `money:P<buyer>` (price only).
* **Rulings & OPEN:** 「商店街的格子」 is read as the 商店街 colour group
  (group 10 in `data/board.json`: 羽泽咖啡厅, 山吹面包房, 银河拉面馆,
  北泽精肉店, 旭汤澡堂 -- not the 商店街 agent itself, which is unbuyable).
  「价值小于等于1200」 is the tile's purchase `price`. [自动] and 「免费」 mean
  the house costs 0 and is not optional. Per TEST-FINDINGS HOST-06, a refused
  build must not pretend a house landed.
* **Executable:** `band_free_house_on_cheap_buy`, `band_free_house_on_shop_street_buy`.

### C-AG-band-02

* **ID:** `C-AG-band-02`
* **Source:** `data/bands.json#Afterglow`
* **Quote:** 「免费在该格子加盖1栋房屋。」
* **Trigger:** the same buy, when the build is legal.
* **Condition:** the tile may carry another house (build caps).
* **Effect:** exactly one house appears, and the buyer's money falls by the
  purchase price only (not the house cost).
* **Frame:** `houses:T<tile>`, `money:P<buyer>`.
* **Rulings & OPEN:** build caps are the tile's printed level limit
  (rulebook-doc.md:157). A veto (e.g. 「不可盖房」) blocks the free house too
  (HOST-06); the buy itself still lands.
* **Executable:** `band_free_house_on_cheap_buy` (price 600 + free house).

---

## Open questions

| OPEN | text | notes |
|---|---|---|
| OPEN-像往常一样-undo | 「取消所有受到的效果」 scope | does it undo money already paid? |
| OPEN-场上 | 「场上的」 (ONE OF US partner) | undefined (README index) |
| OPEN-触发结算 | 「[结算]」 / 「触发结算」 (global) | undefined (README index) |
| OPEN-分摊 | 「收益平分」 / 分摊 | undefined (README index) |
| OPEN-半价取整 | half of an odd 「基础购买价格」 | unspecified |
| OPEN-少于四格 | sunset with fewer than four housed deeds | designation set undefined |
| OPEN-取整顺序 | sunset X: divide then ceil-to-10? | vs ceil each term first |
| OPEN-传送主要移动结算 | teleport-as-main-move settle | TEST-FINDINGS §6 item 1 |
| OPEN-afterglow式移动 | 「初始Afterglow角色的[主动]（1）」 | which character? |
| OPEN-减半取整 | half-speed / other halvings, odd amounts | unspecified |
| OPEN-@Tsugu | 「除@Tsugu ycm以外」 (tiny-can (1)) | garbled sheet mention |
| OPEN-@Tsugu-ycm | 「视为打出1张@Tsugu ycm」 (tiny-can (2)) | not a card id |
| OPEN-每三回合 | fire-pot 「每四回合没有使用」 | stable historical ID; whose turns? |
| OPEN-2次cd | moca skill's old 「2次使用cd」 | **moot:** deleted by the new text |
| OPEN-每圈 | tomoe [主动]（2） [巴] status / old 「每圈限一次」 | stable ID; status/lap lifecycle |

---

## Findings

### C-AG-yolo-01 (genuine, stays failing)

* **Book:** 「你的任意[投掷]结果结算前：打出此卡，并[投掷]1d4，使原[投掷]结果增加此次1d4的结果。」 +
  rulebook-doc.md:126 「使用后的非[持续]手卡进入弃卡区」.
A used non-[持续] hand card must enter the 弃卡区.
* **Test:** `card_ag.rs::yolo_adds_1d4` (plain failing; no ignore).
* **Note:** the numeric half of the clause is honoured. Only the card's zone
  after use is wrong. Intermittent in the forall (other seeds take a
  [反击] path that does consume the card).
