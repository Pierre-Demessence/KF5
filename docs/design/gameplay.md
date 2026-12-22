# Gameplay

What the game does and why. It takes its feel from King's Field IV and is not a copy of it (`docs/decisions.md` D4; `docs/design/references/king-s-field-iv.md` says what is known of the original): a first-person walk through a dark, grim world at a slow, deliberate pace, melee with heavy weapons that take time to swing and a bar that decides how hard a swing hits, armour that weighs, a few strangers of few words and no hand-holding. The level, the creatures, the items, the characters, the lines, the screens and the menus are its own: nothing of the original's content is reused, and no scene or screen is made to match a picture of it. Only the HUD follows the user's pictures closely, and the three views of `docs/design/look.md` follow their framing, light and range of colours. The layouts of the item cue, the equipment screen, the conversation, the title and the pause menu are the game's own, designed where each screen is built, so what this document says of those screens is what each shows and does, not where anything sits.

| Where it comes from | What |
| --- | --- |
| The original, confirmed | The HUD's five elements and how each fills; a swing has a startup, an active part and a stamina recovery delay, inside the ranges of the wiki's frame data; a swing with too little stamina only clinks off; the red bar decides how hard a swing hits (full: the most, half: half), and running leaves it at zero for a moment; one button attacks, and items are taken and strangers talked to with the action key (the manual). |
| The original, reported by one source | Damage kinds and a resistance per armour slot; heavy armour stops running; monsters strike without warning, even from behind; health never regenerates; the player starts with nothing. |
| Invented here | Every number below, each a first guess kept in `src/game/tuning.rs` and tuned at the two stops of milestone M1 (`docs/roadmap.md`); the power formula, the glancing blow's threshold and its tenth of the damage (the manual's swing at zero does none), the bonus on a recovering monster, flinch and hit-stop, the flash and the jolt of a monster that takes a blow; holding the attack button to ready the weapon and letting go to strike, the weapon's impact time and the bar's slower refill while it is readied; the load rule, the run's cost and that an empty bar never stops a run; the keys; the three monsters, the items, the stranger, the lines and the world. |

## The game in one minute

You wake in a dark ravine under storm clouds. A hooded stranger sits on a rock before a small fire. He says little, but speaks of a hatchet someone left: it leans on the cliff behind him. You take it (it floats into view and turns: the cue for "you got an item"), open the equipment screen and set it in your hand. You go up the ravine, fight a worm that rises out of the ground, and pass a cleft into a misty forest. A waystone there sets where you wake. You meet walking dead, find armour and a heavy weapon on a fallen traveller, and reach a ring of standing stones where a guardian in rusted plate waits before a stone gate with two torches. When it falls, the gate opens; you step through and the prototype ends. Walking the path without a stop takes about 2 minutes; the fights, the reading and the looking make up the rest of the 5 to 10 minutes.

## Controls

Keyboard and mouse. Keys are physical positions, so on an AZERTY keyboard WASD is ZQSD. There is no jump: the original's manual lists no jump button and the world has no gap to cross.

| Input | Action |
| --- | --- |
| W, S | walk forward, back |
| A, D | strafe left, right |
| Shift | run (see Moving) |
| Mouse | turn and look up and down (moving it up looks up); a count of movement turns the view 0.07 degrees, about 56 degrees to the inch on a mouse of 800 counts to the inch |
| Left and Right arrows, Up and Down arrows | turn (90 degrees a second), look up and down, for play without the mouse |
| Left mouse button, F | attack: hold to ready the weapon, let go to strike (see Fighting) |
| E | the action: talk, take an item, touch a waystone |
| R | eat a herb |
| Tab, I | equipment screen |
| F6 | open or close the [model viewer](../technical/rendering.md#model-viewer) |
| Esc | pause menu; frees the mouse |

The action key works on the nearest thing within 2.0 m and within 60 degrees of where the player looks, and that thing shows a one-word prompt ("E Talk", "E Take", "E Touch") low in the view, for as long as the key would act on it. The original turns a full circle in about 10 seconds; the arrows here take 4, because the mouse is the main way to turn.

Clicking the window grabs the mouse: the cursor is hidden and kept in the window, and the click is not an attack. The view follows the mouse's own movement and not the cursor's place, so it keeps turning at the window's edge. Esc opens the pause menu and frees the mouse; Esc again, or Resume by a key, goes on with the game and the mouse stays free until a click; a click on Resume goes on and grabs the mouse at once.

A window without the focus stands still like a paused game: the keys held, the presses and the mouse's movement are forgotten and the mouse is freed. When the focus is back the game goes on with the mouse free. While the game stands still no step runs, so nothing moves and no bar, timer or flicker advances, and the picture is drawn at 45 % of its light with the HUD as it is (the equipment screen takes the picture's place and is not dimmed). The title says what the game is doing: it ends with `paused` while the game stands still, with `equipment` under the equipment screen, with `title` on the title and with `click to look` while it runs with the mouse free. The pause menu and the equipment screen pause the game too.

- **Equipment screen:** W and S or Up and Down choose the slot (weapon, head, body, legs), A and D or Left and Right choose the item, E wears the shown item or takes it off when it is the worn one, Tab, I or Esc closes (Esc here does not pause). The mouse works it by pointing: the plate of a slot that is not chosen, one of the two arrows of the item's name (only where the slot holds more than one item) and the prompt (only where E does something) light up under the cursor, and a left click on a slot chooses it, on an arrow shows the item before or after, and on the prompt does what E does. Pointing alone chooses nothing. A click on the slot that is chosen, which is lit already, a click anywhere else, another button and the wheel do nothing, so the item shown stays. It opens only while the game runs: not in a pause, nor while an item is being taken, the stranger talks, the player is waking or dying, or the gate has been stepped through. While it is open the world is not drawn, the mouse turns nothing, the cursor is shown and free, and no press made under it reaches the game, then or after it closes; a key still held when it closes counts as held. A mouse that was grabbed when the screen opened has its cursor put in the middle of the window, over no target, and is grabbed again when the screen closes, so the game goes on without a click; a mouse that was free stays free. The item turns in real time, from the start at each opening. Without the focus the screen stays open and hears nothing, the pointer included, and the title says `paused`; while open with the focus it says `equipment`.
- **Pause menu** (Resume, V-Sync, Quit; Volume joins them when the sound is made): it opens on Resume. W and S or Up and Down choose a row and go round at the ends, A and D or Left and Right set V-Sync off and on and do nothing on the other rows, Enter or E acts (Resume resumes, V-Sync turns over, Quit ends the game and the process exits 0), Esc closes it as it opened it. The mouse works it as it works the equipment screen: the row under the cursor is lit and pointing alone chooses nothing, a left click on a row chooses it and does what Enter does on it (a click on Resume also grabs the mouse), and a click on nothing, another button and the wheel do nothing. A mouse that was grabbed has its cursor put in the middle of the window, over no row. Tab opens nothing in a pause and the game's other keys are not heard. The game stands still under it, drawn at 45 % of its light with the HUD as it is.
- **Title:** it shows when the window opens with no `--start` (with one, the window opens on the game). Enter begins the game where a game starts without `--start`, with the mouse free; Esc quits; the mouse works its one prompt: it lights under the cursor and a click on it begins the game as Enter does and grabs the mouse. No other key is heard. **Ending:** Enter, or a click on its prompt, starts again; Esc opens the pause menu.

## Moving

Slow on purpose. Walk 3.0 m/s, strafe 2.4, back 2.0, run 5.0. Eye height 1.6 m, radius 0.35 m, a step up or down of 0.45 m. The eye glides onto a step, up or down, in the time a tread takes (the player is on it at once). A slope above 45 degrees cannot be walked, so the player never falls. The eye rises and falls by up to 0.04 m with the walk, one cycle for each 1.8 m walked (a run bobs faster, standing still not at all), and the bob fades in and out over 0.25 s so the eye never jumps. Walking forward or back and sideways together is no faster than the faster of the two speeds: a diagonal has no bonus. Looking up and down stops at 75 degrees. The view is drawn between the last two 1/60 s steps and the mouse turns it at every frame, at once and never smoothed, so neither judders on a fast display.

Shift and Forward held together make a run, as long as Back is not held and the load is within the limit below. No press is needed, so either key may go down first, and the red bar may hold any amount, even none: a run costs the bar 0.30 a second, the bar does not refill meanwhile, and the run goes on with the bar at 0 for as long as the keys are held. It ends when Shift or Forward is released, when Back is held (backing up is never a run) or when the load goes over the limit. Running never fails for want of bar, and what it costs is the next swing (see Fighting).

The load is the sum of the worn items' weights, out of a capacity of 18.0 that the equipment screen shows as `x.x / 18.0`. Above 60 % of the capacity (10.8) the player cannot run.

`--start NAME` puts the player at one of four places, for checking, with what the player holds there: `ravine` (the wake-up, at the first stretch of the ravine; the default) and `stranger` (3 m from the stranger, beside his fire, facing him) hold nothing; `forest` (the first waystone, at the cleft's exit) has the Rusted Hatchet and the Hide Cap worn and two herbs in the pack; `gate` (the second waystone, before the guardian's ring) has the Grave Maul, the Hide Cap, the Padded Coat and the Wrapped Boots worn, the hatchet in the pack and three herbs, a load of 14.7 that is over the limit to run. A worn item is in the pack too, and a thing that a start holds does not lie in the world as well. `--weapon hatchet` or `--weapon maul` takes that weapon and puts it in hand at the start of the window, in place of the start's own, which stays in the pack; with no `--weapon` the player holds the start's own weapon, or none. A `--screenshot` draws a weapon only when `--weapon` is given, except `--view ravine-fight`, which draws the hatchet unless it is told the maul, and `--view item-get`, which draws none (the cue holds the item where the weapon would be). `--screenshot --view forest-gate` shows the Warden at its post before the gate, `--view ravine-monster` shows the first worm risen and alert, `--view ravine-fight` shows the player 3.3 m from it with a swing in progress, and `--view item-get` shows the player 1.2 s into taking the Rusted Hatchet from where it leans, 1.7 m before it: the hatchet has floated into view and begun to turn.

## The bars

As in the original's HUD (`docs/design/references/target-look.md`), and all of them fill from the left, except the orb, which fills from the bottom:

| Element | Shows | In M1 |
| --- | --- | --- |
| Orb | health: 80 at most, no regeneration; herbs and waystones heal | live |
| Red bar | the swing bar: how hard the next swing hits; a run spends it | live |
| Arc around the orb | magic points | empty: no magic yet (B4) |
| Blue bar | the spell bar | empty |
| Small bar | breath, for swimming | empty: no water yet (B5) |

## Fighting

One attack button. You see the weapon in your right hand at the right of the view, held nearly upright with its head high and leaning a little away under its weight, the fist closed round the grip on the bottom edge and the arm, bent at the elbow, coming up from the lower right. Readied, it is drawn back over your right shoulder; the strike comes down onto the middle of the view, where the blow lands, and stops a little below it. A swing has four parts: the startup (the weapon draws back; nothing hurts yet), the held part (the weapon stays drawn back for as long as the button is down once the startup is over; nothing hurts yet), the active part (it moves through its arc and hurts what it touches, from the weapon's impact time on) and the return (it comes back; the player can walk meanwhile). Pressing the button starts the startup. Holding it readies the weapon for as long as the player likes, and letting go strikes at once: the active part starts in the step the button is up, with no wait. A click readies and strikes: the button is up when the startup ends, and the active part starts then. A new swing cannot start before the return ends: a press during the swing is lost, but a button pressed during it and still down as the return ends starts the next swing then, which the hold readies as usual. A click during the swing keeps nothing for later. With no weapon in hand the button does nothing. The swing goes on only while the game does, so a weapon readied when the game stands still (a pause, a window without the focus, the equipment screen, an item cue) strikes in the first step after it in which the button is up.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Startup: attack pressed
    Startup --> Held: startup over, button down
    Startup --> Active: startup over, button up
    Held --> Active: button up
    Active --> Return: active part over
    Return --> Idle: return over
    Return --> Startup: return over, button down
```

The swing bar decides the power. From the press to the start of the active part, while the weapon is readied (the startup and the held part), the bar refills at half the weapon's refill rate; a run costs the bar as always and stops that refill, so holding the button is no way to run free. When the active part starts the swing's power is what the bar holds, and the bar drops to 0. It stays at 0 for the active part and the weapon's recovery delay after it, then refills at the weapon's refill rate (0.5 a second with no weapon in hand). So a player who swings again at once hits weakly, one who waits hits hard, and one who holds the weapon readied gains power at half the rate the bar refills at rest, up to a full bar.

A power below 0.25 is a glancing blow: the weapon clinks off for a tenth of the damage, with no flinch. From 0.25 up, the damage factor is `0.25 + 0.75 x power`. So a swing's damage follows how full the bar is when the active part starts: full, all of it; half, 62.5 %; a quarter, 44 %; empty, a tenth, never none (the manual's swing at zero does no damage; here it still scratches). A run takes 0.30 of the bar a second: one of 3.3 s empties it, and a swing right after a run of about 3 s is still a glancing blow, since the startup refills the bar by only 0.11 (hatchet) or 0.14 (maul) at most; a short run costs little. A player who stops for a moment before the first blow hits hard.

A swing touches what is within the weapon's reach and within 60 degrees to each side of where the player looks. Every reach runs from the attacker's centre to the target's edge: the distance between the centres is at most the reach plus the target's radius. A weapon has a damage for each of three kinds, slash, hit (blunt) and stab. Damage to a monster is the sum, over the kinds, of the weapon's damage times the monster's weakness to that kind, times the damage factor, times 1.5 while the monster is recovering (after a strike or a flinch). A hit the player lands, a glancing one too, freezes everything for 0.06 s (four steps of the game), and a power of 0.8 or more makes the monster flinch, unless it is asleep, rising or sinking (a hit wakes a sleeper instead). A glancing blow takes the 1.5 as well when the monster recovers. The weapon reaches what it strikes at its impact time, a time into the active part (0.08 s for the hatchet, 0.15 s for the maul): nothing is hurt before it, and what is in the sweep from then until the active part ends is. Each monster is hit at most once by a swing. The swing's times count in steps of 1/60 s, so a phase lasts the whole steps that reach its time and the startup, the active part and the return together last their sum; the held part lasts as long as the button is down.

A monster's strike has one kind and one damage. Damage to the player is that damage times one minus the worn items' defence against that kind (each piece gives a fraction per kind), never below 1. A hit the player takes kicks the view down by 4 degrees, which eases back over 0.2 s (the dip is 4 degrees times the square of what is left of the 0.2 s), and flashes the picture red for 0.2 s; it does not stagger the player or stop the swing.

## Monsters

Each follows its row. A monster is a circle; circles do not overlap and slide round one another. A strike touches the player, once, from its impact time to the end of the strike (the moment the picture shows the blow land: a worm's head reaches the ground at the end of its strike, so it touches in that last step alone, wherever the player stood while the head came down), when the player's circle touches what comes down. A strike brought down (the worm's body, a club, a maul) touches a lane along where the monster faces, from its centre out to the strike's reach, as wide as its row says (0.8 m for the worm: its body where it lands): the player is touched when his centre lies ahead of the monster's, at most the reach plus 0.35 along where it faces and at most half the width plus 0.35 to either side, so the strike hurts only what the picture shows it land on. A strike that sweeps (the Warden's sweep) touches an arc instead: the distance between the centres is at most the reach plus 0.35, and the player lies inside the arc's whole angle, centred on where the monster faces. A monster's circle is there while it lives, a sleeping mound's too, and the player slides along it. Where the player looks does not matter, so a monster can strike from behind the player's view. A monster turns at 120 degrees a second: toward the player only while it is alert, never from the first step of its windup to the last of its strike, so a player who steps out of its line while it rears is not struck; a walker also toward where it walks, unaware or on its way back. It begins its windup only when the player is within its attack distance and within its aim (an angle to either side of where it faces, judged after that step's turn), and its cooldown is over. The cooldown starts with the strike and runs down only while the monster is alert (it turns meanwhile), so after a recovery, or a flinch that cuts a strike or a recovery, the monster waits out the whole of it; a flinch itself neither starts a cooldown nor ends one. None strikes before its impact time, and none walks or acts during a conversation, an item cue, the waking, the player's death or the ending.

The Husk and the Hollow Warden walk. While **unaware**, one stands, or shambles round its loop. It notices the player within its notice distance with no solid thing (a rock, a trunk, a stone, the shut gate) between them, or when it is hit; it then brings its weapon up for 0.5 s without moving and is alert. Alert, it walks straight at the player once it faces within a quarter turn of the way it goes, stops short of him, and slides along trunks, rocks, the other monsters and the player, on the slopes and steps the player can walk. It has no path-finding, so a trunk can stall it (B10). When the player is beyond its giving-up distance it walks back to its post, keeping its health and losing its cooldown, turns the way it stood, lowers its weapon (0.5 s) and is unaware again (a loop begins again at the post). On the way back its weapon is still up, so it is alert at once when it notices the player or is hit; while it lowers the weapon, either raises it again from where it is.

A flinch cancels the monster's windup or strike and makes it recover for 0.6 s (it takes the 1.5 meanwhile, as in a strike's recovery; a flinch never shortens a recovery that is already running, so the monster keeps the longer of what is left and 0.6 s); the Hollow Warden never flinches. A killed monster falls for 1.5 s and is gone; it stays dead until a new game. A living one is whole and back at its post, asleep or unaware, after the player dies.

A monster that takes a blow shows it, whether the blow glances, kills it or wakes it. The blow has a strength, 0.25 for a glancing blow and otherwise 0.5 + 0.5 x power (a full bar gives 1, a power of 0.25 gives 0.625). The monster flashes, brighter and redder, at the strength of the blow, the flash falling in a line to nothing 0.30 s after it (`docs/design/look.md`, Monsters, has the colour). Unless it flinches or dies, it also jolts back for 0.35 s: the flinch's own recoil (the head pulled back, the whole body ducking), scaled by the strength, quick out and slow back, added to what the monster is doing, so a worm that sways or rears is pushed back and settles into it again. The mound round a burrow never jolts. A worm that a blow wakes is rising from that moment, and its chain jolts as it comes up. A harder blow flashes more and jolts further, and a later blow replaces the flash and the jolt of an earlier one. Both run only while the monsters act: the hit-stop that follows the blow, a conversation and an item cue hold them still. A monster that took no blow shows neither, and neither does one that is back at its post after the player's death.

A worm's phases:

```mermaid
stateDiagram-v2
    [*] --> Sleeping
    Sleeping --> Rising: player within the wake distance, or a hit
    Rising --> Alert
    Alert --> Windup: in range, aimed, cooldown over
    Windup --> Strike: the strike sets the cooldown
    Strike --> Recovery
    Recovery --> Alert
    Alert --> Flinch: hard hit
    Windup --> Flinch: hard hit
    Strike --> Flinch: hard hit
    Recovery --> Flinch: hard hit, under 0.6 s of recovery left
    Flinch --> Alert
    Alert --> Sinking: player beyond the sink distance
    Sinking --> Sleeping
    Alert --> Dying: killed, from any phase
    Dying --> Gone
```

A walker's phases; a Husk also flinches as the worm does, on its way back too, and both die as the worm does:

```mermaid
stateDiagram-v2
    [*] --> Unaware
    Unaware --> Raising: notices the player, or a hit
    Raising --> Alert
    Alert --> Windup: in range, aimed, cooldown over
    Windup --> Strike: the strike sets the cooldown
    Strike --> Recovery
    Recovery --> Alert
    Alert --> Returning: player beyond the giving-up distance
    Returning --> Alert: notices, or a hit
    Returning --> Lowering: at its post
    Lowering --> Unaware
    Lowering --> Raising: notices, or a hit
```

| Monster | Where | Health, radius | Weakness (slash, hit, stab) | Behaviour |
| --- | --- | --- | --- | --- |
| Mawworm, a pale worm in a burrow, rooted | the ravine | 40, 0.6 m | 1.0, 1.0, 1.3 | Sleeps as a low mound until the player is within 7 m; rises (0.8 s); turns to face the player and sways; when the player is within 3.0 m and within 10 degrees of where it faces (its aim) and its cooldown is over: windup 0.8 s (it rears back and hisses), strike 0.2 s (it drops forward and lands at its end, reach 3.0 m, a lane 0.8 m wide), recovery 1.0 s with its head in the ground, then a cooldown of 1.0 s (it starts with the strike and runs down only while the worm is alert), then again; sinks back (0.8 s) when the player is beyond 9 m and is not in a windup, strike or recovery, keeping its health and losing its cooldown. Strike: hit 14. |
| Husk, a walking dead in rags with a club | the forest | 80, 0.4 m | 0.8, 1.3, 0.6 | Stands, or shambles round a loop at 0.8 m/s; notices the player within 12 m; walks at 1.6 m/s and stops 2.0 m away; when the player is within 2.1 m and within 15 degrees of where it faces and its cooldown is over: windup 0.9 s (club overhead), strike 0.25 s (it lands 0.2 s in, reach 1.8 m, a lane 0.6 m wide), recovery 1.2 s, then a cooldown of 0.8 s. Gives up when the player is beyond 20 m. Strike: hit 18. |
| Hollow Warden, a guardian in rusted plate with a maul | the stone gate | 260, 0.7 m | 0.6, 1.0, 0.5 | Stands until it notices the player within 14 m; walks at 1.3 m/s and stops 3.0 m away; attacks when the player is within 3.1 m: it smashes when he is within 2.4 m, and sweeps beyond that. Smash: aim 15 degrees, windup 1.2 s, strike 0.3 s (lands 0.25 s in, reach 3.2 m, a lane 1.0 m wide), recovery 1.4 s, hit 38. Sweep: aim 45 degrees, windup 0.9 s, strike 0.3 s (lands 0.15 s in, reach 3.6 m, arc 150 degrees), recovery 1.0 s, slash 26. A cooldown of 1.0 s after either. A windup begun while its health is under half takes three quarters of the time. Gives up when the player is beyond 24 m. |

## Items and equipment

Four slots: weapon, head, body, legs. The pack holds what has been taken; the equipment screen shows one slot at a time with the item turning large, and the mannequin with what is worn; a mark shows which item is worn. The screen opens on the weapon slot. The slots go in that order and round (down from the legs is the weapon again), and a slot's items go in the order they were taken and round as well; moving to a slot shows the item it wears, or its first when it wears none. The screen shows how many items the slot has and which of them is shown, and E wears the shown item or, when it is the one worn, takes it off. A slot with nothing taken for it shows "Nothing" and E does nothing there. The load is written as `x.x / 18.0` over a gauge with a notch at the running limit, and over the limit the screen says "Too heavy to run". The weapon numbers are damage by kind (slash, hit, stab), the reach, then the startup, the active part, the impact time (how long into the active part the weapon reaches what it strikes), the return and the recovery delay in seconds, then the refill rate in bar per second. The startup, active part and delay of both weapons lie inside the ranges of the original's frame data. The armour numbers are defence by kind.

| Item | Slot | Weight | Numbers | Where |
| --- | --- | --- | --- | --- |
| Rusted Hatchet | weapon | 2.4 | damage 11, 3, 0; reach 1.8 m; 0.45, 0.25, 0.08, 0.40, 0.30 s; refill 0.5 | leaning on the foot of the cliff beside the stranger |
| Grave Maul | weapon | 9.0 | damage 5, 28, 0; reach 2.3 m; 1.00, 0.36, 0.15, 1.00, 1.60 s; refill 0.28 | on the fallen traveller in the forest |
| Hide Cap | head | 0.9 | defence 0.06, 0.04, 0.05 | the fallen traveller |
| Padded Coat | body | 3.2 | defence 0.12, 0.10, 0.08 | the fallen traveller |
| Wrapped Boots | legs | 1.6 | defence 0.04, 0.05, 0.03 | the fallen traveller |
| Healing Herb | none | 0 | heals 20 health | beside the second worm; on the forest path |

You start with nothing worn and nothing in the pack (`--start` can give more, see Moving). The pack holds each thing once and the herbs by count, and a worn item is in the pack too. An item that is not in the pack, or that does not go in the slot, cannot be worn; wearing an item into a slot that holds one puts the old one back, and it stays in the pack. The load is the sum of the worn weights and the defence is the sum per kind of the worn pieces. The weapon in hand is the one the weapon slot holds, and changing it ends a swing in progress. R eats a herb: with a herb in the pack and health under the most, it heals 20 (never above the most) and the herb is used up; at full health, or with no herb, nothing happens and the herb is kept. The load slows only the player's running; a swing's times never change.

## Taking an item

Items lie in the world: the Rusted Hatchet leans on the foot of the cliff (its butt on the floor and its top on the slope, so it lies nearly down), and the other things lie flat on the ground, the herbs in the open and the traveller's four round his body, each with its top turned away from it and none touching him (the maul beyond his head, the coat beyond his feet, the cap and the boots at his sides; no wall or rock is near enough to lean on). With the item in front and within reach of the action key (the nearest of the items and the waystones within 2.0 m and 60 degrees of the look), the key takes it: the item floats from where it lies into view in 0.7 s, then turns slowly about its own upright axis (40 degrees a second) for 2.2 s with its name shown (174 steps of 1/60 s in all), then flies down into the player's stomach in 0.5 s (30 steps), shrinking and going on turning, and goes into the pack as it arrives. The name goes as the item leaves. The item is the picture's one subject, so it is held large and centred, and as tall in the picture whichever it is (its longest side covers 45 % of the picture's height), so the maul and the cap fill the view alike; a window too narrow for the width it reaches as it turns holds it farther off, so that it stays whole in the picture. It is held a little above the middle (4 % of the height), which leaves room under it for its name, and it is tipped 15 degrees toward the viewer and leans 14 degrees: the tip and the lean show a second face, so that a flat blade reads as a solid, and the lean gives it a held look. These numbers were set with the picture beside `06-item-get.png` for the feel, a comparison and not a match: the layout is this game's own. An item lying in the world is lit so that it reads against the ground in the ravine's dark by its brightness, as it does in the forest, and its light rises as it floats in, with no jump when the cue takes it over (the numbers are in `docs/design/look.md`, Items, and where it sits and how it moves in `docs/technical/rendering.md`). The weapon in the player's hand is not drawn during the cue, the scene is not dimmed and the HUD stays. The world stands still during the cue: nothing walks, swings or refills, no monster acts, the view is locked (the mouse and the arrows do not turn it) and every key but the action key is dropped, not kept for later. What the screen shows runs out as in any other moment: the red flash of a hurt and the dip of the view with it, the waystone's touch and the fade-in after a death do not stay frozen over the item. The action key sends the item on its flight early once the cue has lasted 1 s (a press 60 steps after the first); a press during the flight changes nothing. An item in the cue or in the pack no longer lies in the world, so no item is taken twice, and a death keeps the items taken.

## Talking

The action key next to the stranger (within 2.0 m of his head and 60 degrees of the look) starts a conversation: in half a second the scene is dimmed to half its light, the view eases onto his face and he turns his head from his fire to you, and his lines type in letter by letter (40 letters a second) in a box (at most two rows a line). The action key shows the rest of a line, then goes on to the next. The world stands still while he talks: nothing walks, swings or refills, a swing in progress ends, no monster acts, the mouse does not turn the view, the equipment screen does not open and every key of play but the action key is dropped (Esc still pauses). After the last line the world goes on at once, as the scene brightens and he turns back to his fire. Talking to him again gives one last line, and he never gives a thing.

The people of this game say little: three or four short lines at most. They speak of their own world and never explain the game; the keys are the hints' business.

His lines:

1. "You woke. Most do not."
2. "The last one left his hatchet here."
3. "Then he went into the forest."

When you return: "Leave me to my fire."

## Hints and prompts

Each hint shows once in a game, low in the view, for 8 seconds or until the player acts on it (`src/game/story.rs`):

- after waking: "Walk: WASD or ZQSD. Look: mouse. Act: E."
- when the first item is taken: "Tab: pack and equipment."
- when the first weapon is worn: "Hold click or F to ready, let go to strike. A strong blow needs the red bar full."

The first goes once the player walks and the last once a swing strikes, but not before 3 s, so that what else they say is read; the pack's goes when the equipment screen opens. A new hint takes the place of the one that shows. No prompt and no hint shows while the player wakes, takes an item, hears the stranger or dies, and a hint's time stands still then. A player who starts with things in the pack, or with a weapon in hand, is not told how to use them.

## The world

Metres, y up, north is yaw 0. One terrain of about 480 x 400 m. The path is about 330 m long.

| Place | Distance along the path | What is there |
| --- | --- | --- |
| The wake-up | 0 m | A flat stone floor between steep cliffs, 14 to 22 m wide, storm clouds above. The stone doorway at the back of a notch cut into the foot of the left cliff, between two walls of masonry, two torches inside the notch and steps up to it that the player can climb, 25 m ahead: shut, and it cannot be opened. A red-brown patch of ground. The player wakes lying down: the view fades in from black over 2 s while it rises from 0.3 m over the ground to the eye height and comes down from 40 degrees up, at the clouds, to level. No key is heard meanwhile (Esc still pauses). It comes after the title and with `--start ravine`, not after a death and not in a `--bench` run. |
| The stranger | 15 m | On a rock against the right cliff, facing a small fire (light, flicker) on the side the player comes from. The Rusted Hatchet leans on the cliff 4 m behind him. |
| The first worm | 50 m | In a side alcove 5 m off the path, visible from 14 m. |
| The second worm | 85 m | Beside the path among boulders; a herb lies near it. |
| The cleft | 110 m | The ravine narrows, then opens: the sky and the fog lighten over 30 m (the atmosphere blends from storm to mist). |
| The first waystone | 125 m | A stone statue at the cleft's exit: touch it to heal and set where you wake. |
| The weeping grove | 160 m | The weeping tree with its hanging leaves, giant trunks fading into fog, motes drifting; a herb on the path. |
| The husks | 190 m and 230 m | One standing off the path, one walking a loop across it. |
| The fallen traveller | 250 m | Beside the path: the Grave Maul, the Hide Cap, the Padded Coat and the Wrapped Boots. |
| The guardian's ring | 300 m | A ring of standing stones; the Hollow Warden stands before a stone gate with two torches. The second waystone stands at the ring's edge, 20 m before it. |
| The gate | 330 m | Shut by a slab while the guardian lives; once it has fallen the slab sinks over 3 s and the way is open for the rest of the game, a death included; the doorway leads into the dark; stepping in ends the game. |

The atmosphere is a function of the position along the path: the ravine has near-black fog and dark storm clouds; the forest has pale grey-green fog, a pale sky and motes (`docs/design/references/target-look.md`).

## Dying, waystones and the ending

At 0 health the view falls (the eye drops 1.2 m in 0.8 s) and fades to black over 2 s, no key is heard and no monster acts; the player stands at the last waystone touched (the wake-up point before any; `--start forest` and `--start gate` count as having touched their waystone, so a tester who dies there is not sent back to the ravine) with full health and a full swing bar, keeping the weapon in hand, the pack and the worn items, and the view comes back from black over 1 s. Touching a waystone (the action key within 2.0 m of its statue's centre and within 60 degrees of the look) heals fully, sets the respawn point and shows a touch flash for 0.4 s; the original's statues only save, and a spring heals, so this is more generous.

Stepping through the open gate drops the keys, stills every monster and fades the view to black over 2 s, without the HUD. The closing screen then shows its two lines, "The gate stands open." and "What lies beyond is for another day.", with "Press Enter" under them, and lends a grabbed cursor back. Enter, or a click on "Press Enter" (which also grabs the mouse), starts a new game from the wake-up, whatever `--start` and `--weapon` said: every monster, item, flag and hint is back as at a first start. Esc opens the pause menu, which takes the closing screen's place until it closes. Nothing is saved.

## Title and pause menu

The title shows the misty forest of the view `forest-clearing` at 60 % of its light, with its motes and clouds drifting, the name "HOLLOW GATE" (a placeholder) in large pale letters and "PRESS ENTER" under it. The pause menu shows a panel with the heading "Paused" and the three rows, V-Sync with its state, "On" or "Off", at the right of its plate, over the dimmed view and the HUD.

## Left out

A gamepad (B1), caves and dungeons (B2), saving (B3), magic and the use of the arc and the blue bar (B4), more weapons, armour, monsters, places, elements, ailments, swimming, falls and weapon wear (B5), shields (B6), levels and experience (B7), key rebinding (B8), monsters that steer round obstacles (B10).
