# DAM

You are a beaver. Your dam is your fishing rod: the bigger it gets, the bigger the things the river carries into it, and the bigger the bosses it attracts. Design notes are in `BLUEPRINT.md` and `FEEL_BLUEPRINT.md`.

A [BBA Arcade](https://github.com/MahmoodKhalil57/bba-arcade) game. Play it at https://mahmoodkhalil57.github.io/dam/ or in the arcade at https://mahmoodkhalil57.github.io/bba-arcade/games/dam/.

This repository works on its own and as the arcade's `games/dam` submodule:

- **On its own**, the arcade packages come from the arcade's repository through git (`Cargo.toml`), and `node build.mjs` / `node publish.mjs` build and publish this game's own site (`dist/` is this repo's `main` branch, served by GitHub Pages). Needs Rust with the `wasm32-unknown-unknown` target, `wasm-bindgen-cli` and Node.
- **In the arcade** (`git clone --recurse-submodules https://github.com/MahmoodKhalil57/bba-arcade`), the arcade builds it with everything else and its local packages replace the git ones. Commit and push here first, then the arcade records the new commit.

The whole game, including its title screen, co-op menu, HUD and sounds, is written in Rust (Bevy + Rapier) and compiled to WebAssembly: WebGPU where the browser has it, WebGL2 otherwise. The engine-level parts are the arcade packages (the arcade's `packages/`, see its README). This crate is only DAM (`src/`):

| File | What |
| --- | --- |
| `lib.rs`, `main.rs` | the game as a library (its plugins, `arcade()`), and the program that runs it (`bba_app::ArcadeApp::run`) |
| `cmd.rs` | every command DAM understands (`GameCmd`), and the parser for the page's text commands |
| `invariants.rs` | what must always hold, checked every frame in debug builds |
| `tests/sim.rs` | headless gameplay tests (walk, dam, weapons, pause, exact replay) |
| `title.rs`, `hud.rs`, `sounds.rs` | title + co-op menu, the HUD (from the HUD state `player.rs` publishes), the sound recipes |
| `world.rs`, `dam.rs`, `things.rs`, `player.rs`, `ai.rs`, `combat.rs`, `econ.rs`, `data.rs` | the game |
| `gfx.rs`, `models.rs` | DAM's look on top of bba-nature and bba-lowpoly |
| `net.rs`, `save.rs`, `debug.rs` | co-op protocol, saves, test commands |

- **The dam.** Twelve columns from bank to bank, each made of twigs (height) and mud (the seal). The pond only rises as high as the **lowest** column, so a gap anywhere drains it. Bare twigs leak; roughly one mud per twig seals a column. Over time the river silts leaky columns (twigs slowly turn into mud, so the column seals but settles lower), and mud with too few twigs slumps. Loose layers carry load: water pressure on loose twigs (more the deeper they sit), a tall loose twig stack's own weight, the weight of mud no twigs reinforce (soaked mud stands lower). While a column is overloaded its strain builds and it creaks; at the limit its top layer breaks off and falls behind the dam as real bundles and clumps, which wash away unless you put them back. About one mud clump per twig bundle keeps a column sound. Felled trees drop logs; hold click on a held log to chew it into twig bundles (rarer wood gives more and stronger twigs). Dig mud clumps with **E** at the dark patches on the banks. The river also carries loose twigs that snag on the dam by themselves, mostly mid-river and a few per minute. Drop, throw or just push twigs and mud against the dam: whatever a beaver has touched joins the column it reaches (pushed in at a bank, the end column). The otter pays in **coins**. The HUD strip at top left shows every column and where the water spills.
- **Progression.** Each river has a goal height (3.5 m on the first, 8 m on the last). Raise every column to it. As the dam grows, waves of enemies come for it, sooner, bigger and tougher the closer you are (at 25/50/75% a wave comes right away), and they tear material out of the columns they hit. A finished dam calls the river's boss; beating it reveals the raft. Losing a boss fight wrecks a quarter of the dam, so you rebuild and it comes back.
- **Quest and weapons.** Finishing the quest-giver's request brings a mid-tier boss (trophy + meat). Then the quest-giver hands over a special weapon. The otter sells weapons from Rocks (stackable, thrown one at a time) up to the Plasma Laser (60,000 coins). Earn coins by farming the lure mini-boss, or by selling the fish a tall, sealed dam fills the pond with.
- **Tail slam.** Left click with empty paws slams the tail into a strip directly behind the beaver.
- **Saving.** Autosaves every 10 s to the browser (localStorage); the title screen offers **Continue**.
- **Co-op.** On the title screen, **Host co-op** opens a room and shows a code; friends type it and press **Join** (or open the game with `?room=CODE`). The handshake goes over the public relay by default, or the arcade's signal worker when one is configured (see the arcade's README). The host runs the world; guests move locally and send their actions. If a friend can't get in (some networks block direct connections), the host turns on a free relay on their own Cloudflare account: **Friends can't join?** on the title (Settings → Online), open Cloudflare, paste the codes.
- **Graphics.** Water, sky and grass come from `bba-nature` (WESL shaders in the arcade's `packages/nature/src/shaders/`). URL switches: `?gl=1` / `?gpu=1` force a renderer.
- **Pause and settings.** **Esc** pauses (a solo world stops; a co-op world keeps going) and offers Resume, Settings and Save & quit to title. Settings (also on the title screen): fullscreen, field of view, shadows and bloom (turn them off on weak machines), the FPS readout, camera bob and shake, volume, mouse sensitivity, invert Y, every key, and the co-op relay (Online). Prompts show the keys you bound.
- **First visit on WebGL2** freezes for 20 to 30 s while the browser compiles every shader (the page says so). Chrome caches them, so later visits start in about 5 s. WebGPU compiles in the background and doesn't freeze.

| Loop | Command | Edit to playing |
| --- | --- | --- |
| Desktop window (fastest) | `bash play.sh` (`--play` skips the title) | a few seconds |
| Headless gameplay tests | `cargo test --features dyn --profile fast --test sim` | ~10 s |
| This game's own site | `node build.mjs` (`--only webgpu`), `node publish.mjs --push` | ~30 s (first build: minutes) |
| In the arcade: browser, auto rebuild + reload | `node dev.mjs dam` at the arcade root, then `http://localhost:8080/games/dam/?gpu=1` | ~20 s |
| In the arcade: build into its `dist/` | `node build.mjs dam` at the arcade root | ~20–30 s |
| Release build | `--release` on either build | several minutes |

The first build of each renderer compiles Bevy once (about 5 minutes); after that only the changed crates rebuild. URL switches: `?play=1` skips the title screen (continuing a save if there is one), `?room=CODE` fills in the join code.

**Tests.** The page exposes `BBATEST`: `cmd(name, arg)` runs a debug command (`state`, `tp`, `aim`, `spawn`, `press <button>`, `slide <slider> <value>`, `type <field> <text>`, `pause 1|0`, `setting <name> <value>`, `lock 1|0`, `ui`...); `EV` holds the last payload of every event, `H` the HUD state, `CAMV` the camera, `mode` title or play. The arcade's browser tests (`tests/` there) use these, and the headless tests here and the arcade's `tools/brp.mjs` send the same commands.

