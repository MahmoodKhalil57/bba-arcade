# The How to Fish *feel* blueprint (pulled from the decompiled code and game data)

**The formula in one sentence:** nothing ever snaps. Every moving thing (camera, hands, held items, UI, creatures) chases a target through a **spring, a velocity controller or an overshooting ease**. The world is flat-coloured low-poly made "crunchy" with **pixel-quantized noise**, and every action answers with a **pop, a sound and a physical reaction**.

> Where the numbers come from: the game uses Unity 6 with URP. Most tuning values are inspector fields that the decompiled code doesn't contain. Numbers here are either hardcoded in the C# or read from the serialized materials. Where a value is only a code default (the prefab may override it), it says so.

---

## 1. The 10 feel rules (never stated, always followed)

| # | Rule | How the code does it |
|---|---|---|
| 1 | **First person, with the hands as the star.** | You only see your own hands and the item in them. Your own body and legs are deleted on your client. Every other player is a fully procedural body: stepping legs, IK arms, a spring-lagged head. Third person only exists for inspecting a fish and for the death cam. |
| 2 | **Held things are physics chasing a target, never parented to you.** | `vel = (target − pos) × moveSpeed × holdPct + smoothedPlayerVel × k`. Angular velocity comes from the angle-axis error. **holdPct ramps 0→1 when you grab**, so items glide into your hands. Speed is capped while the item touches a wall, so it pushes softly instead of jittering. Smoothed player velocity makes items **lag and then catch up** when you start or stop, which is how weight reads. |
| 3 | **The viewmodel is a sum of small offsets fed into a spring.** | Bob + sway (from look delta, clamped) + strafe tilt + fall offset (`−velY×k`) + breathing curve + look-lag + recoil + shake are added into one target. A jointed rigidbody follows that target, rotating around a pivot. |
| 4 | **The camera moves with your body, and it's subtle.** | Head bob frequency and amplitude scale with speed, and **footstep sounds fire at the bob's low point**, so sound and view match. Fall pitch is `velY × 0.25°` (SmoothDamp 0.08 s), which springs back on landing. Strafe roll is 1° (0.15 s). There's no sprint FOV. Mouse look has no smoothing at all. |
| 5 | **Shake is a spring, not noise.** | A 2D rigidbody on a spring joint is kicked in a random direction. Repeats are weaker (`force/(i+1)`). The result offsets the camera position **and** rotation (×10). It falls off with distance (full under 10 m, none past 100 m). **Only explosions shake** (1000, boss 1500, lava 2500). Punches and shots don't. |
| 6 | **Hits are instant and physical, with no hitstop.** | The fist lerps on a curve and damage lands the frame it arrives. On the way back the fist tracks the target. Fists alternate, and input is buffered. Melee adds a random sideways arc. Force goes into **the exact body part that was hit, at the hit point, and never downward** (`y ≥ 0`). Explosions push along `normalize(dir + (0,2,0))`, so everything flies **up**. There's no time freeze and no creature flash. |
| 7 | **Every number and label pops with overshoot.** | Show: scale 0→1 over 0.25 s, easeOutBack. Hide: scale →0 over 0.1–0.25 s, easeInBack. Damage numbers get a random ±25° tilt, drift along their tilted up direction, and turn red on a kill. Hitmarkers pop the same way at the world point. Bars drop instantly while a **ghost bar** follows over 0.5 s. The boss bar jolts on a spring. Money counters roll up over 1 s (easeOutQuart). |
| 8 | **Showing off is a performance.** | The kill-score sequence **types itself out** (0.01 s per letter, keyboard clicks). Each row pops 1.1→1 when done, bonus rows arrive every 0.5 s, the multiplier pops 1.25→1, and the score counts up (`lerp 5/s`). |
| 9 | **Sound is designed, not just triggered.** | Each sound has a pool of slightly detuned sources (pitch 0.95–1.175 in 0.025 steps, used round-robin). There's a **cooldown per sound name** (0.1 s), so doubled sounds can't happen. Impact volume and sound tier scale with the approach speed along the contact normal (`dot(−v, n)`), with a 0.15 s cooldown per item. Your own sounds play in 2D while everyone else's are 3D, with four distance presets (3–10, 5–25, 15–50, 25–150 m). |
| 10 | **Creatures are physical puppets, not animation clips.** | Fish are segmented ragdolls with hinge motors that fire random alternating bursts, plus hops toward the water on land. Crabs and spidercrabs step procedurally: raycast foot targets placed ahead by velocity, alternating leg groups, step and lift curves, FABRIK IK with poles. Hats and bobbles swing on springs driven by **acceleration**. |

---

## 2. The visual recipe

| Layer | What How to Fish does |
|---|---|
| Colour | Flat low-poly. Almost no textures: UVs point into a **32×32 palette swatch**. Normal map strength 0.2, smooth lighting (not cel), baked lightmaps plus probes. Characters get fake subsurface scattering (orange, power 1.5). Food tints toward cooked brown (0.65, 0.41, 0.18) and then black. |
| "Crunch" | **Pixel-quantized noise everywhere**: water surface 400 px, foam 10, specular 5, sky 75×30, sun 190, clouds 170/400. Smooth 3D shapes with pixel-art surfaces. |
| Sky and fog | Banded gradient sky (top #0077FF → bottom #4393FF, 6–8 bands, noise 0.15) with a hard-edged pixel sun. Exp² fog #8BC7FF at density 0.01, the same on every island. Cloud sphere that follows the camera, drifting very slowly. |
| Water | Two crossing sines (freq 0.88/0.5, speed 0.4/0.75, height 0.01/0.02), used both visually and for buoyancy. Depth fade from shallow #007CB1 to deep #00264C. White foam where the water meets edges, cyan ripple rings #94DEFF, pixel specular. Tiles re-centre on the player. Underwater: fog 0.3, tint #0077AB, pixelated distortion overlay. |
| Foliage | Wind vertex sway (speed 2.8, scale 0.15). Grass is a two-tone gradient (#41552F → #9BA44F) that bends when the player walks through it. |
| Hover | A white, slightly animated **outline** on whatever you're about to grab (thickness 0.0075), plus a world-anchored label that pops in. |
| Status overlays | Noisy coloured vignette: damage red (snaps to 1, fades at 2.5/s), poison magenta, fire dark red, eating orange. Saturation drops toward −60 as health falls. |
| Fonts and UI | A chunky rounded font. Easing: easeOutQuad 55×, easeOutBack 27×, easeInBack 16×. Standard duration 0.25 s, quick exits 0.1–0.15 s. Buttons scale to 1.1 on hover. |

---

## 3. Numbers worth copying

| System | Value |
|---|---|
| Hold controller | Velocity chases the target (gain × holdPct). holdPct ramps up on grab. Speed is capped while colliding. Smoothed player velocity is added. Items in hand bob with the camera. |
| Throw | Hold to charge `t / maxTime`. Below a small threshold it's a **drop**, above it a radial fill appears. The item **pulls back toward you as it charges**. Release adds `camForward × charge × maxForce`, plus the viewmodel's own velocity and spin. The thrower is ignored for collisions until the item is 0.75 m away horizontally / 1.25 m vertically. |
| Eat | Hold click. The item moves along a curve toward the mouth with a stronger hold force. A chew loop and crumb particles start partway through. Letting go drops progress back. Finishing plays a swallow and shrinks the item into the mouth over 0.25 s. The jaw angle follows the eat curve. |
| Head bob | Only while grounded and moving. Frequency is `lerp(1.5, 3)` Hz by speed, amplitude ×0.6 × speed. SmoothDamp 0.08 s. Footstep sound plays at the low point (volume 0.075 walking, 0.15 sprinting). |
| Camera tilt | Fall pitch `velY × 0.25°` (0.08 s). Strafe roll 1° (0.15 s). |
| Recoil | Aim climbs by a random ±x and a fixed +y, lerped at 25/s, **with no recovery**. The weapon model gets kicked and springs back. The body is pushed back. |
| Shake | Spring-driven. Repeats get weaker. Linear falloff from 10 to 100 m. Explosion 1000, boss 1500. |
| Explosion | Flat 100 damage within 3.5 m. Push direction `dir + (0,2,0)`. Items already moving over 25 m/s get no extra force. Underwater blasts spit up 3–5 dead fish. Nearby explosives chain. |
| Hit feedback | Hitmarker: 0→1 over 0.25 s easeOutBack, then 1→0 over 0.25 s easeInQuad, red on a kill. Damage number: tilted ±25°, 0.5 s in (easeOutBack, drifting along its tilt), 0.5 s out. Invulnerability after a hit: 0.25 s. |
| Kill score | Types at 0.01 s per letter. First row, then 1.0 s, then a bonus row every 0.5 s. Rows collapse away 1 s after the sequence ends. |
| Audio | Detuned round-robin pools. 0.1 s cooldown per sound name. Impacts: tier by speed, volume `lerp(min, max, invLerp(v0, vMax, speed))`. Your own sounds in 2D. |
| Death | Ragdoll inherits your velocity, gets random spin, plus the killing force. The camera starts at your head and pulls back to 1.5–8 m (lerp 10/s). Hold to give up for 1 s. |

---

## 4. Where DAM v2's feel falls short

| Rule broken | What DAM v2 does now |
|---|---|
| 1 Hands are the star | Third-person orbit camera. There's no viewmodel, so you watch a beaver from behind instead of *being* one. |
| 2 Physics holding | The velocity controller is close already (gain 14, cap 25). But there's no grab ramp, no lag from your movement, no cap while touching walls, and no pull-back while charging a throw. |
| 3 Viewmodel spring | None: no sway, bob, fall offset or breathing. |
| 4 Camera with the body | No head bob, tilt or fall pitch. Footsteps are silent. |
| 5 Spring shake | Shake is random per-frame jitter with linear decay, and it fires on lots of minor events. |
| 6 Physical hits | Hits flash the enemy red instead of pushing at the hit point. Knockback is flat. Explosions don't throw things upward. |
| 7 Overshoot pops | Floating text drifts and fades, toasts slide in. Nothing uses easeOutBack. No hitmarker, ghost bars or hover outline. |
| 8 Performed showing-off | The kill montage slides rows in. No typing, clicks or counting up. |
| 9 Designed sound | Every sound is a bare oscillator beep. No samples, no pitch pools, no impact-speed tiers, no 2D/3D split. |
| 10 Puppet creatures | Fish are rigid single meshes. Wolves and bears swing their legs with a sine and have no foot planting. |
| Visuals | Lambert flat colours, a plain plane of water, plain fog. No pixel-quantized noise, banded sky, depth-faded water, foam, wind sway or grass. |

---

## 5. Rebuild plan for DAM (Three.js), most impact first

1. **First-person beaver with a paw viewmodel.** Two furry paws and the tip of your snout and teeth at the bottom of the screen, on a separate camera layer. The paws reach to per-item grip points (lerp along a curve, overshoot allowed) and sway, bob and breathe through one spring. Your tail slap becomes a whip across the bottom of the view. Other beavers stay full bodies (see 9). Gnawing becomes the teeth biting forward on the beat.
2. **Upgrade holding.** Add the holdPct ramp, smoothed player velocity, speed caps while colliding, the item pulling back as you charge, a radial charge ring, the throw inheriting your paws' velocity, and no self-collision until 0.75 m.
3. **Camera body feel.** Speed-scaled bob with footstep sounds at the low point, fall pitch `velY × 0.25°`, 1° strafe roll, and FOV-scaled sensitivity. Remove mouse smoothing.
4. **Spring shake.** Replace the jitter with a damped 2D spring (offset plus ×10 rotation) and use it only for explosions, timber and bosses, with falloff from 10 to 100 m.
5. **Pop UI kit.** One helper for `popIn` (0.25 s easeOutBack) and `popOut` (0.15 s easeInBack). Use it for damage numbers (tilted, drifting), hitmarkers, prompts, pouch slots, ghost health and boss bars, and a 1 s twig counter. Make the kill montage type itself out with click sounds.
6. **Sound kit.** Small sampled sounds (or richer synthesized ones) in detuned round-robin pools, a 0.1 s cooldown per name, impact volume and tier from `dot(−v, n)`, your own sounds in 2D and others' in 3D with distance presets.
7. **Physical hits.** Apply force at the hit point with `y ≥ 0`, explosions along `dir + (0,2,0)`, items flung upward, and fish spat out of the water. Drop the red-flash tint and use a hitmarker plus a damage pop instead.
8. **Visual crunch.** Palette-swatch materials, a banded pixel sky with a hard sun, Exp² fog matched to the sky, and a water shader (depth fade, edge foam, pixelated specular and ripples, two crossing sines shared with buoyancy). Add wind sway on foliage, an instanced gradient grass that bends around beavers, and a hover outline (inverted hull) on what you're about to grab.
9. **Puppet bodies.** Procedural stepping legs with raycast foot targets ahead by velocity and two-bone IK for other beavers, wolves and bears. Segmented fish (2–3 bodies on hinges) that flop with motor bursts. Spring-lagged heads and tails driven by acceleration.
10. **Status overlays.** A noisy coloured vignette (damage, eating, poison), desaturation as health drops, an underwater tint with pixel distortion, and a death cam that pulls back from your head.

**Checklist:** for every new object or event, ask: *does it chase its target through a spring or overshoot ease, does it make a sound that depends on how hard it happened, and does something physically react?* If any answer is no, it will feel dead.
