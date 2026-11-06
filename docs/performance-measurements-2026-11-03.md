# Simulation timing — 3 November 2026

Dev profile (`opt-level = 1`), desktop CPU, synthetic terrain. Run with
`cargo test --bin hoi4-mobile perf_probe -- --ignored --nocapture`.

* Empty world, no divisions: after indexing states by controller
  (`World::country_economy`), 800 states / 80 countries cost 1.8 ms per game day (was 41.7 ms).
* War on a 9600-province grid, border rows attacking every 24 h (80 battles running):

  | Divisions | ms per game hour | worst hour |
  |---|---|---|
  | 200 | 1.06 | 1.8 ms |
  | 1000 | 1.7 | 5.2 ms |
  | 4000 | 5.5 | 17.5 ms |

  Phases at 4000 divisions (ms per game hour, averaged): legacy attack AI 1.6 (it runs every 6th
  hour, so about 10 ms in that hour), HQ/command bonuses 1.3, battles 0.9, movement 0.9, training 0.7.

Caveats: every division in the test is outside any army, which overstates the legacy attack AI.
Rendering, UI, the logistics ticks driven by the session and the Android CPU are not included.
Frame-level numbers from the device are still needed: F3 or `HOI4_PROFILE=1` writes `perf.log`.
No optimisation of the war tick has been done yet.

## The freeze when time is switched on (found from the user's perf.log, 3 November 2026)

`perf.log` from the device showed ordinary frames at 3-5 ms CPU and two frames whose `simulation`
section took 62 s and 77 s. Frame time is not the cause: one frame may run up to 192 game hours
(`MAX_HOURLY_TICKS_PER_FRAME`), and each tick was very expensive with the real scripts.

Reproduced headless with the user's real 1.15.4 scripts on a synthetic world of one state per real
country (308 countries); `cargo test --bin hoi4-mobile perf_probe_real_scripts -- --ignored --nocapture`
with `HOI4_DATA` and `PROBE_DAYS`:

| | first game day | later days |
|---|---|---|
| before | 30-33 s | 1.6-2.2 s per day |
| after the fixes above | 9.5-12 s | 0.27-0.30 s per day |
| plus mission-only initialization for non-player countries | 1.2 s | 0.21-0.30 s per day |

98 % of the time was `tick_decisions`. Causes, in order of impact:

1. `has_dlc` is unsupported while the DLC selection is unverified, so every decision whose `allowed`
   block mentions it was an error for every one of the 308 countries (380k recorded errors) even
   though it names one country. The evaluator does not short-circuit. A top-level `tag`/`original_tag`
   conjunct naming another country now decides the block is false; errors dropped to 89k.
2. Each of those errors was re-run through a full transaction every day (about 47,600 per day).
   An unchanged recorded failure of an inactive decision is no longer re-run; outside the daily pass
   an active decision is only touched once its deadline has passed.
3. Every transaction, even a no-op, recomputed modifiers for all countries, command bonuses for all
   divisions and building slots for all states, and copied the global flags into all 308 countries.
   These now run only when the transaction changed their inputs.
4. Read-only trigger checks cloned the whole country state (`research`); `research_ro` borrows the
   session copy when its date and flags are current.

5. `initialize_decisions` evaluated all 3158 decisions for each of 308 countries (8-9 s, once). Countries
   that the player does not control are only ever asked about mission decisions (`days_mission_timeout`,
   about 13 %), so they now get just those, and everything else is evaluated on demand. The player's country,
   and every country when no player is set, is still initialized in full. Recorded errors: 3167.

Still open: 0.2-0.3 s per game day at 308 countries is still too much for fast game speeds on a phone
(at one day per second it is a quarter of a core on a desktop; speed 5 is far above that).
Numbers are the dev profile on a desktop CPU; a phone will be slower. Not measured: divisions in the
real game (every refresh above also scales with them).

## Threads (3 November 2026)

Before this change the game ran on one thread: no `std::thread`, no rayon, no channels anywhere in `src/`.
Target device: Exynos 9611 = 4x Cortex-A73 + 4x Cortex-A53 (the first note of this file said 2+6, which was wrong).

`src/parallel.rs` (std only, no new dependency): `for_each_mut` hands chunks of a slice to worker threads
from a shared queue. Contract: every item is processed by exactly one thread, independently, so the result
never depends on the thread count or on scheduling; callers merge in a fixed order. Thread count:
`HOI4_THREADS`, else the core count (at most 8). Worker stack 16 MiB (script parsing and evaluation recurse).

First use: the weekly AI research choice (`ResearchWorld::ai_choose_many`). It touches only the country
itself, so it is exact. The daily `tick_country` stays sequential because it can clear global flags that the
next country reads.

Verification: unit tests (any thread count gives the same output), a test that `ai_choose_many` equals the
sequential `ai_choose` for 1, 2, 4 and 8 threads, and an ignored real-data probe
(`real_scripts_threading_is_bit_identical`, needs `HOI4_DATA`): 9 game days of the user's 1.15.4 scripts,
308 countries, 1 thread vs 4 threads, research state (6.6 MB) and campaign state (1.1 MB) byte-identical.

NOT measured: any speed-up. The machine used for development has one core, so the 4-thread run is
slower there (thread overhead only). The gain has to be measured on a multi-core device.

`GameSession` is now `Send + Sync` (the only obstacle was the `RefCell` control cache in `World`, now a
`RwLock` holder; a compile-time test guards it). Second use: the hourly recomputation of command bonuses for
every division in `Warfare::tick_hour` (1.3 ms per game hour at 4000 divisions in the war probe) runs through
`parallel::map`, an order-preserving parallel map that stays on the calling thread below 256 items.
Test: 960 divisions with real battles over 48 game hours end in byte-identical `Warfare` state for 1, 4 and 8
threads.

Threads are started per call (scoped threads), not kept in a pool; that costs a few tens of microseconds
per thread and is why small inputs run serially. A persistent pool would need `unsafe` or a different design
and was not attempted.

Next candidates, in order of how much each costs now: the daily decision checks (an exact scheme exists:
evaluate candidates in parallel against a snapshot, commit the first one that would change something,
re-evaluate the rest; worth it only if few candidates change anything per day), the per-country part of the
production/construction daily loops, and map preparation for drawing (80 % of ordinary frame CPU).
