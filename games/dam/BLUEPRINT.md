# The How to Fish blueprint (pulled from the decompiled code)

**The formula in one sentence:** everything is a physics object you hold in your hand. One simple, physical verb pulls *live, dangerous, valuable* things into your hands. Friends, physics and deadpan jokes then turn every routine action into a story.

---

## 1. The 10 rules the game follows (without ever saying so)

| # | Rule | How the code does it |
|---|---|---|
| 1 | **No menus. Everything happens in the world.** | You sell by throwing the item into the shopkeeper's *mouth* or a sell box. A bought item appears *in your hand*. Quest NPCs *eat* the items you throw at them. Roulette bets are real items placed on the table. The slot machine takes a drip fish thrown into its hole. The journal is a "thinking" cloud. |
| 2 | **You hold one thing at a time, and it's a physics object.** | Velocity pushes the item toward a hold point, and it still bumps into the world. Hold to charge a throw, tap to drop. Fish, corpses, trophies and weapons all use the same system. |
| 3 | **The catch arrives alive and fights back.** | A fish comes out alive and flops *toward the water*. If it reaches the sea it's deleted. You can't pick up or pocket a live creature: you have to slam it into the ground, punch it or shoot it. Some lunge (25 damage), poison, or launch into the air. Seagulls dive in to steal your loose catch. |
| 4 | **The verb is physical skill, with no minigame or progress bar.** | The cast goes as far as the bait's momentum carries it. You only get a bite **while you drag the bait** (reel). The rod visibly bends (35° at 250 force). Smashing the hooked fish into the ground *is* the damage. |
| 5 | **Survival pressure feeds back into the core loop.** | Hunger starts at 100 and drains. At 0 you lose 5 HP per tick. You only regenerate health above 80% fullness, and regen costs fullness. You eat your catch from your hand (hold click), and cooked food is better. So every catch is a choice: **eat, sell, quest, or gamble?** |
| 6 | **Co-op is held together by consequences.** | Money is shared. Friendly fire is on (at ×0.25 damage). Death leaves a **ragdoll corpse that carries your voice**: friends carry it and **slap it back to life**. Giving up and respawning costs your whole inventory. You can't respawn during a boss fight. Nobody travels to the next island unless the whole team is within 15 m. Boss HP rises by 50% per extra player. |
| 7 | **The tone is deadpan and absurd.** | NPCs talk in lowercase about tiny personal problems ("this long-legged creature has been stealing my beer"). Shopkeepers eat things ("yum yum", "bluuuurgh"). A boss lure is an empty beer can the NPC drank first. Shooter-montage bonuses ("360 No Scope", "Fly Fishing", "From Beyond The Grave"). Dynamite underwater spits out dead fish. Drip fish names wave in rainbow colors. |
| 8 | **Showing off earns money.** | Kill-score bonuses *multiply each other* and multiply the creature's sale value (Impressive is ×2 for 5+ bonuses). An NPC literally asks you for trick shots. |
| 9 | **There's a gambling and collecting layer.** | 10% of creatures are drip (shiny), which is purely cosmetic and goes to the journal and the slot machine. Roulette doubles an item's value, multiplies it by 35 on green, or destroys it. The slot machine gives skins with 70/20/10 odds. 31 achievements unlock NPC outfits for your character. |
| 10 | **Exploration has its own reward.** | A shared physics boat (keys from a quest, motor upgrades, radar). Random mini islands appear 300 m ahead of the boat. A **second currency (euros) only comes from mini islands**, which gives you a reason to sail. |

---

## 2. The loop at three time scales

- **Micro (10–30 s):** cast → drag the bait → bite → reel → slam or punch the catch → **decide** (eat, sell, quest, bet). Things can go wrong along the way: it escapes into the sea, a seagull steals it, it bites you, or a friend hits you.
- **Meso (5–10 min):** earn money → buy a better rod, lure, weapon or pockets → bring an NPC its quest item.
- **Macro (one island, ~20–40 min):** NPC quest chain → absurd ritual to summon the boss → 5-minute boss fight (phase 2 at 50% HP) → trophy plus meat → an unlock *item* (USB stick, boat keys, coordinates) → the whole team travels together.

## 3. Island template (5 islands, an end goal of "get back home")

| Slot | Content |
|---|---|
| Lure tier | A normal lure (sets the fish table) and a matching mini-boss lure: Beginner → Standard → Professional → Scientific. |
| New ability | One per island: crab rod → fishing rod → boat → grill → guns and attachments → bow. |
| Shop NPC | Buys anything you throw at it and eats it on camera. |
| Quest NPC | A tiny, absurd personal request. They eat what you bring, and the reward is an *item* (bait, lighter, boat keys, USB stick with coordinates). |
| Boss ritual | Absurd and physical: a beer can on the hook, tuna laid out on the grass, a whale thrown into a volcano. |
| Boss | One signature move, plus a phase 2 at 50% HP, plus one hazard: minion waves, a poison trail, lava pools, or poop volleys from the air. |
| Rewards | A trophy flung into the air (sells high, works as a skin token), `players + 2` meat, an achievement, and a skin. |

## 4. Numbers worth copying

| System | Value |
|---|---|
| Health and hunger | 100 / 100. Hunger starts draining 1500 ticks after you eat, at −1 per 300 ticks. At 0 hunger, −5 HP per 150 ticks. Regen +5 HP per 100 ticks (costs 5 hunger), only above 80% hunger. |
| Poison and fire | Poison: 5 damage per interval, 5 times. Fire: 10 damage per interval, 4 times. Both ignore invulnerability. |
| Revive | Hold to slap. Comes back with 25 HP and 2 s of invulnerability. Respawning instead drops your whole inventory. |
| Drowning | After 2 s with your head underwater, 10 damage every 0.5 s. |
| Friendly fire | On by default, at ×0.25 damage. |
| Inventory | 3 slots, buy more up to 9. One item in hand. |
| Boss | HP = base × (1 + 0.5 × (players − 1)). Damage = base × (1 + 0.2 × (players − 1)). 5-minute timer. Phase 2 at 50%. Only one boss at a time. |
| Drip (shiny) | 10% + Wishbone upgrade bonus. Cosmetic only. |
| Price | `worth × random weight × cooking curve × gamble multiplier × kill-score multiplier` |
| Explosives | 100 damage, 3.5 m radius. Underwater blasts spawn 3–5 dead fish. Explosions chain. |
| Roulette | 37 slots. Red/black ×2, green ×35. A loss destroys the bet. |
| Team | Up to 8 players. Easy / Normal / Hard = creature HP ×0.75 / 1 / 1.25 and damage to players ×0.5 / 1 / 1.25. |

---

## 5. Checklist for building a new game on this blueprint

Swap out **only the verb ("fishing")**. The replacement verb must:
1. **Physically pull live, valuable, dangerous things into the world**, ideally things that try to escape.
2. **Take analog physical skill** (aiming, momentum, timing), not a progress bar or a menu.
3. **Be calm alone and chaotic with friends.**

Then keep the rest: one-hand physics holding, eat/sell/quest/gamble choices, ragdoll corpses that carry your voice and come back with a slap, shared money with friendly fire, throwing things into an NPC's mouth, absurd boss rituals, trick-shot multipliers, and the drip/roulette/slot-machine layer.

## 6. Why DAM v1 wasn't fun (where it broke the blueprint)

| Broke rule | What DAM v1 did |
|---|---|
| 1 No menus | Shop and beacon were pop-up menus; trading was a button. |
| 3 Catch fights back | Logs were dead objects that never tried to escape. |
| 4 Physical skill | "Hold E" filled a progress bar. That's a timer, not a skill. |
| 5 Survival pressure | No hunger, so every log only had one use. |
| 6 Co-op glue | Single-player: no corpses, no slap revive, no shared money. |
| 7 Tone | NPC dialogue was generic, with no absurdity. |
| 8 Showing off pays | Bonuses paid flat twigs instead of multiplying value. |
| Boss ritual | Pressing a "Build beacon" button instead of an absurd physical ritual. |

## 7. DAM rebuilt to fit the blueprint (sketch)

- **Verb: the dam *is* the fishing rod.** The river carries things downstream, and whatever hits your dam gets caught: logs, fish, angry otters, crates, a lost soldier's helmet, a crocodile. **A bigger dam catches bigger things.** You also fell trees physically: aim the fall, then chew the trunk with a mouse rhythm, not a progress bar. The tree can land on a friend.
- **The catch fights back:** a caught critter climbs over the dam and runs, or bites. You slap it with your tail or slam it into rocks before the current takes it again. Herons steal fish lying around.
- **Hunger:** beavers eat bark and fish from their paws. Eating costs you materials you could have built with.
- **No menus:** you feed the Otter trader by throwing things into its mouth. Bought items appear in your paws. You build the dam by physically wedging logs into it.
- **Co-op:** shared twigs, tail slaps hit friends too, a bonked beaver becomes a floppy corpse you can drag out of the river and slap awake. Respawning drops everything you're carrying into the river.
- **Boss rituals:** honey smeared on the dam (bear), a lost sheep tied to the lodge (wolves), a raised flag (army), a crop circle chewed into a field (aliens).
- **Trick shots:** dam-breaker, log-roll kill, and "timber on a flying alien" all multiply the trophy's value.
