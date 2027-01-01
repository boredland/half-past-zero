//! Headless tooling for the simulation.
//!
//!   g2-tools verify <file.g2rp>                       re-simulate a replay, report the first divergence
//!   g2-tools record <out.g2rp> [--ticks N] [--seed S] [--factions eu,gla] [--ai L] [--map NAME]   AI match → replay
//!   g2-tools bench [--ticks N] [--ai L] [--map NAME]  ticks per second for an AI-vs-AI match
//!   g2-tools survey A B [--side F] [--seeds N] [--map NAME]   AI level A against B: every faction pairing, both starts (B may be onslaught)
//!   g2-tools artillery LEVEL [--map NAME]             where LEVEL's artillery stands in its fights, against Easy
//!   g2-tools movement [scenes | play [--map NAME]...] how units get along on the move: staged scenes, Normal-vs-Normal play
//!   g2-tools summary <file.g2rp>                      print the final economy of a replay
//!   g2-tools seats [--map NAME]... [--seeds A..B] [--jobs N] [--log FILE]   Hard against itself, the same side on both seats: wins by seat
//!   g2-tools figures NAME...                          how far apart, how rich and how open maps are, side by side
//!   g2-tools chart NAME                               a map from above as the sim has it, as a PPM picture
//!   g2-tools random FIRST COUNT                       makes the random maps of COUNT seeds: how long it takes, what was wrong with failed attempts
//!   g2-tools maps                                     list importable Generals / Zero Hour maps
//!   g2-tools map-index                                the skirmish maps' names and starts, for the browser build (scripts/build-web.sh)
//!   g2-tools relief NAME                              a map's heights as a PGM picture, water black (scripts/make-films.py)
//!   g2-tools alpha DIR [import [OUT] [--wanted] | dump SUBSTR]   index a 2013 alpha install you own; import decodes it into the client cache, dump prints matching ebx assets' fields
//!
//! `--map` takes "Crater Ridge" (built in, the default), `<gen|zh>:<name>` from `maps` or a random map's
//! name, `random:2:<seed>:400:2`.
//! `--factions` entries may name a general: `eu:bulldog,gla:junkyard`. AI levels: easy,
//! normal (`--ai`, default easy, applies to every player).

use std::io::Write;
use std::process::ExitCode;
use std::time::Instant;

use g2_maps::resolve;
use g2_rules::rules;
use g2_sim::defs::START_CREDITS;
use g2_sim::{
    AiLevel, Faction, MatchSetup, PlayerId, PlayerSetup, Replay, TICKS_PER_SECOND, World, record, verify_replay,
};

fn main() -> ExitCode {
    if let Err(e) = g2_rules::try_rules() {
        eprintln!("bad rules file: {e}");
        return ExitCode::FAILURE;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("verify") => verify(&args[1..]),
        Some("record") => record_cmd(&args[1..]),
        Some("bench") => bench(&args[1..]),
        Some("survey") => survey(&args[1..]),
        Some("generals") => generals(&args[1..]),
        Some("summary") => summary(&args[1..]),
        Some("artillery") => artillery(&args[1..]),
        Some("movement") => movement(&args[1..]),
        Some("seats") => seats(&args[1..]),
        Some("figures") => figures(&args[1..]),
        Some("chart") => chart(&args[1..]),
        Some("random") => random(&args[1..]),
        Some("maps") => maps(),
        Some("map-index") => map_index(),
        Some("relief") => relief(&args[1..]),
        Some("alpha") => alpha(&args[1..]),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage: g2-tools <verify FILE | record OUT [--ticks N] [--seed S] [--factions A,B] [--ai L] [--map NAME] | bench [--ticks N] [--ai L] [--map NAME] | survey A B [--side F] [--seeds N] [--map NAME] | generals [--general NAME] [--map NAME]... | artillery LEVEL [--map NAME] | movement [scenes | play [--map NAME]...] | summary FILE | seats [--map NAME]... [--seeds A..B] [--jobs N] [--log FILE] | figures NAME... | chart NAME | random FIRST COUNT | maps | map-index | relief NAME | alpha DIR [import [OUT] [--wanted] | dump SUBSTRING]>";

fn level(s: &str) -> Result<AiLevel, String> {
    match s.to_ascii_lowercase().as_str() {
        "easy" => Ok(AiLevel::Easy),
        "normal" => Ok(AiLevel::Normal),
        "hard" => Ok(AiLevel::Hard),
        "onslaught" => Ok(AiLevel::Onslaught),
        _ => Err(format!("unknown AI level {s:?} (easy, normal, hard, onslaught)")),
    }
}

fn flag<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match args.iter().position(|a| a == name) {
        None => Ok(default),
        Some(i) => args.get(i + 1).and_then(|v| v.parse().ok()).ok_or_else(|| format!("{name} needs a valid value")),
    }
}

fn faction(s: &str) -> Result<Faction, String> {
    match s.to_ascii_lowercase().as_str() {
        "eu" => Ok(Faction::Eu),
        "apa" => Ok(Faction::Apa),
        "gla" => Ok(Faction::Gla),
        "aoc" => Ok(Faction::Aoc),
        _ => Err(format!("unknown faction {s:?} (eu, apa, gla, aoc)")),
    }
}

fn ai_setup(args: &[String]) -> Result<MatchSetup, String> {
    let factions: String = flag(args, "--factions", "eu,gla".to_owned())?;
    let ai = level(&flag(args, "--ai", "easy".to_owned())?)?;
    let players = factions
        .split(',')
        .map(|entry| {
            let (f, g) = entry.split_once(':').map_or((entry, None), |(f, g)| (f, Some(g)));
            let faction = faction(f)?;
            let general = match g {
                None => None,
                Some(name) => {
                    let id = rules().find_general(name).ok_or_else(|| format!("unknown general {name:?}"))?;
                    if rules().general(id).faction != faction {
                        return Err(format!("{} is not a {f} general", rules().general(id).name));
                    }
                    Some(id)
                }
            };
            Ok(PlayerSetup {
                faction,
                starting_credits: START_CREDITS,
                ai: Some(ai),
                general,
                team: 0,
                start: None,
                colour: None,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let map = resolve(&flag(args, "--map", "Crater Ridge".to_owned())?)?;
    if map.spawns.len() < players.len() {
        return Err(format!("{} has {} player starts, need {}", map.name, map.spawns.len(), players.len()));
    }
    Ok(MatchSetup { map, seed: flag(args, "--seed", 1u64)?, players, options: Default::default() })
}

/// Level `a` against level `b` on one map: all nine faction pairings, each from both starts,
/// for `--seeds` seeds, 20 minutes at most. Prints wins, undecided matches and lengths.
fn survey(args: &[String]) -> Result<(), String> {
    let (a, b) = match args {
        [a, b, ..] => (level(a)?, level(b)?),
        _ => return Err(USAGE.to_owned()),
    };
    if a == AiLevel::Onslaught {
        return Err("the onslaught goes second: survey LEVEL onslaught".into());
    }
    // The onslaught's waves don't depend on its seat, so its matches aren't swapped; they run
    // until well after its last wave instead of the usual 20 minutes.
    let onslaught = b == AiLevel::Onslaught;
    let cap = if onslaught {
        g2_sim::onslaught::wave_tick(g2_sim::onslaught::WAVES) + 10 * 60 * TICKS_PER_SECOND
    } else {
        20 * 60 * TICKS_PER_SECOND
    };
    let swaps: &[bool] = if onslaught { &[false] } else { &[false, true] };
    let map = resolve(&flag(args, "--map", "Crater Ridge".to_owned())?)?;
    let seeds: u64 = flag(args, "--seeds", 1u64)?;
    let side =
        args.iter().any(|a| a == "--side").then(|| faction(&flag(args, "--side", String::new())?)).transpose()?;
    let (mut wins, mut undecided, mut lengths) = ([0u32; 2], Vec::new(), Vec::new());
    let mut pairs = std::collections::BTreeMap::new();
    for seed in 1..=seeds {
        for fa in Faction::ALL {
            if side.is_some_and(|s| s != fa) {
                continue;
            }
            for fb in Faction::ALL {
                for &swap in swaps {
                    let slots = if swap { [(fb, b), (fa, a)] } else { [(fa, a), (fb, b)] };
                    let players = slots
                        .map(|(faction, l)| PlayerSetup {
                            faction,
                            starting_credits: START_CREDITS,
                            ai: Some(l),
                            general: None,
                            team: 0,
                            start: None,
                            colour: None,
                        })
                        .to_vec();
                    let setup = MatchSetup { map: map.clone(), seed, players, options: Default::default() };
                    let mut w = World::new(&setup, rules());
                    while w.winner().is_none() && w.tick() < cap {
                        w.step();
                    }
                    match w.winner() {
                        // Slot 0 is `a` unless swapped.
                        Some(p) => {
                            let lost = usize::from((p.0 == 0) == swap);
                            wins[lost] += 1;
                            pairs.entry((fa as u8, fb as u8)).or_insert([0u32; 2])[lost] += 1;
                            lengths.push(w.tick() / TICKS_PER_SECOND);
                        }
                        None => undecided
                            .push(format!("{:?}/{:?} v {:?}/{:?}", slots[0].0, slots[0].1, slots[1].0, slots[1].1)),
                    }
                }
            }
        }
    }
    lengths.sort();
    let median = lengths.get(lengths.len() / 2).copied().unwrap_or(0);
    println!(
        "{} vs {}: {}-{} ({} undecided{}), length {}..{} s, median {median} s",
        a.name(),
        b.name(),
        wins[0],
        wins[1],
        undecided.len(),
        if undecided.is_empty() { String::new() } else { format!(": {}", undecided.join(", ")) },
        lengths.first().unwrap_or(&0),
        lengths.last().unwrap_or(&0)
    );
    for ((fa, fb), [won, lost]) in pairs {
        println!("  {:?} v {:?}: {won}-{lost}", Faction::ALL[fa as usize], Faction::ALL[fb as usize]);
    }
    Ok(())
}

/// Every general against no general, Hard against Hard, on
/// `--map` (repeatable; default the three survey maps): the general's side against each
/// faction, from both starts; `--general NAME` for just one. Prints each general's wins and losses, then the totals.
fn generals(args: &[String]) -> Result<(), String> {
    let mut names = Vec::new();
    let mut only = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--map" => names.push(it.next().ok_or("--map needs a name")?.clone()),
            "--general" => only = Some(it.next().ok_or("--general needs a name")?.clone()),
            _ => return Err(USAGE.to_owned()),
        }
    }
    if names.is_empty() {
        names = ["Crater Ridge", "zh:Tournament Desert", "gen:Alpine Assault"].map(str::to_owned).to_vec();
    }
    let maps = &names.iter().map(|n| resolve(n)).collect::<Result<Vec<_>, _>>()?;
    // Won, lost and undecided.
    let play = |i: usize, g: &g2_sim::General| {
        let mut score = [0; 3];
        for map in maps {
            for enemy in Faction::ALL {
                for swap in [false, true] {
                    let player = |faction, general| PlayerSetup {
                        faction,
                        starting_credits: START_CREDITS,
                        ai: Some(AiLevel::Hard),
                        general,
                        team: 0,
                        start: None,
                        colour: None,
                    };
                    let mut players =
                        vec![player(g.faction, Some(g2_sim::defs::GeneralId(i as u16))), player(enemy, None)];
                    if swap {
                        players.swap(0, 1);
                    }
                    let mut w = World::new(
                        &MatchSetup { map: map.clone(), seed: 1, players, options: Default::default() },
                        rules(),
                    );
                    while w.winner().is_none() && w.tick() < 30 * 60 * TICKS_PER_SECOND {
                        w.step();
                    }
                    score[match w.winner() {
                        // The general's side is slot 0 unless swapped.
                        Some(p) if (p.0 == 0) != swap => 0,
                        Some(_) => 1,
                        None => 2,
                    }] += 1;
                }
            }
        }
        score
    };
    let picked: Vec<_> =
        rules().generals.iter().enumerate().filter(|(_, g)| only.as_ref().is_none_or(|o| g.name == *o)).collect();
    if picked.is_empty() {
        return Err("no general of that name".to_owned());
    }
    let scores: Vec<[u32; 3]> = std::thread::scope(|s| {
        let runs: Vec<_> = picked.iter().map(|&(i, g)| s.spawn(move || play(i, g))).collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut total = [0; 3];
    for (g, score) in picked.iter().map(|p| p.1).zip(scores) {
        println!("{:<13} {:<22} {}-{}, {} undecided", g.name, g.faction.name(), score[0], score[1], score[2]);
        for (t, s) in total.iter_mut().zip(score) {
            *t += s;
        }
    }
    println!("with a general {}, without {}, undecided {}", total[0], total[1], total[2]);
    Ok(())
}

fn maps() -> Result<(), String> {
    let root = g2_maps::vendored_root();
    let entries = g2_maps::catalogue(&root);
    if entries.is_empty() {
        return Err(format!("no maps under {}: git submodule update --init", root.display()));
    }
    println!("Crater Ridge  (built in, 2 starts)");
    for e in entries {
        let map = std::fs::read(&e.path)
            .map_err(|err| err.to_string())
            .and_then(|b| g2_maps::load(&b).map(|m| m.to_map_def(&e.name)).map_err(|err| err.to_string()));
        match map {
            Ok(m) if m.spawns.len() >= 2 => println!(
                "{}  ({} starts, {:.0}x{:.0}, {} supplies, {} oil){}",
                e.name,
                m.spawns.len(),
                m.width.to_f32(),
                m.height.to_f32(),
                m.supply_piles.len(),
                m.derricks().count(),
                if g2_maps::BRIDGE_ONLY.contains(&e.name.as_str()) { "  starts joined by bridges" } else { "" }
            ),
            Ok(_) => {} // campaign and test maps: no skirmish starts
            Err(err) => println!("{}  (unreadable: {err})", e.name),
        }
    }
    Ok(())
}

/// Writes a picture of a map's heights to the standard output, 512 by 512: water black, the
/// ground from 1 up in quarters of a world unit; its comment holds the map's size.
fn relief(args: &[String]) -> Result<(), String> {
    use std::io::Write;
    const N: usize = 512;
    let name = args.first().ok_or(USAGE)?;
    let map = g2_maps::load_file_named(&g2_maps::vendored_root(), name)?;
    let (w, h) = map.world_size();
    let mut out = format!("P5\n# {w} {h}\n{N} {N}\n255\n").into_bytes();
    for k in 0..N * N {
        let at = |k: usize, size: f32| (k as f32 + 0.5) / N as f32 * size;
        let (x, z) = (at(k % N, w), at(k / N, h));
        out.push(match map.water_y(x, z) {
            Some(_) => 0,
            None => (128.0 + map.ground_y(x, z) * 4.0).clamp(1.0, 255.0) as u8,
        });
    }
    std::io::stdout().write_all(&out).map_err(|e| e.to_string())
}

/// Indexes an alpha install and reports what it holds; `import [OUT]` decodes its sounds,
/// movies, textures and models into the client's cache (default: see
/// `g2_frostbite::import::default_cache`); `dump SUBSTRING` prints the fields of every ebx
/// asset whose name contains SUBSTRING (case-insensitive), to read gameplay numbers off.
/// The output stays on this machine: it is EA's content, read from the user's own copy.
fn alpha(args: &[String]) -> Result<(), String> {
    use g2_frostbite::{Alpha, import, res_type};
    let dir = args.first().filter(|a| !a.starts_with("--")).ok_or(USAGE)?;
    let t0 = Instant::now();
    let a = Alpha::open(std::path::Path::new(dir)).map_err(|e| e.to_string())?;
    println!(
        "{} superbundles, {} bundles: {} ebx assets, {} resources, {} chunks ({:.1} s)",
        a.superbundles,
        a.bundles,
        a.ebx.len(),
        a.res.len(),
        a.chunk_count(),
        t0.elapsed().as_secs_f32()
    );
    let mut kinds = std::collections::BTreeMap::<u32, usize>::new();
    for e in a.res.values() {
        *kinds.entry(e.res_type.unwrap_or_default()).or_default() += 1;
    }
    let label = |t: u32| match t {
        res_type::TEXTURE => "texture",
        res_type::MESH_SET => "mesh set",
        _ => "",
    };
    for (t, n) in &kinds {
        println!("  res {t:08x} {n:6} {}", label(*t));
    }
    match args.get(1).map(String::as_str) {
        Some("import") => {}
        Some("dump") => return dump(&a, args.get(2).ok_or(USAGE)?),
        _ => return Ok(()),
    }
    let out = match args.get(2).filter(|a| !a.starts_with("--")) {
        Some(p) => std::path::PathBuf::from(p),
        None => import::default_cache().ok_or("no data folder for the cache: set G2_ALPHA_CACHE")?,
    };
    let t0 = Instant::now();
    let mut progress = |part: &str| println!("{part} ({:.0} s)", t0.elapsed().as_secs_f32());
    let report = if args.iter().any(|a| a == "--wanted") {
        import::import_wanted(&a, &out, &import::Wanted::game(), &mut progress)
    } else {
        import::import(&a, &out, import::Parts::default(), &mut progress)
    }
    .map_err(|e| e.to_string())?;
    print!("{}", report.summary());
    println!("written to {} in {:.0} s", out.display(), t0.elapsed().as_secs_f32());
    Ok(())
}

fn dump(a: &g2_frostbite::Alpha, needle: &str) -> Result<(), String> {
    let needle = needle.to_ascii_lowercase();
    let matching: Vec<&String> = a.ebx.keys().filter(|n| n.to_ascii_lowercase().contains(&needle)).collect();
    // External links name a partition by GUID only; reading every partition's header once
    // turns them into asset names, which is what makes a general's power list readable.
    let names: std::collections::HashMap<[u8; 16], &str> =
        a.ebx.keys().filter_map(|n| Some((a.asset(n).ok()?.file_guid, n.as_str()))).collect();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for name in matching {
        let p = match a.asset(name) {
            Ok(p) => p,
            Err(e) => {
                writeln!(out, "{name}: {e}").map_err(|e| e.to_string())?;
                continue;
            }
        };
        writeln!(out, "== {name}").map_err(|e| e.to_string())?;
        let mut seen = vec![false; p.instances.len()];
        if let Some(i) = p.instances.iter().position(|i| i.guid == p.primary_guid) {
            seen[i] = true;
        }
        if let Some(v) = p.primary() {
            dump_value(&mut out, &p, &names, v, 1, &mut seen).map_err(|e| e.to_string())?;
        }
        writeln!(out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Prints a value indented by `depth`, following each internal link the first time it is
/// met (the instances form a graph, often with back links).
fn dump_value(
    out: &mut impl Write,
    p: &g2_frostbite::ebx::Partition,
    names: &std::collections::HashMap<[u8; 16], &str>,
    v: &g2_frostbite::ebx::Value,
    depth: usize,
    seen: &mut [bool],
) -> std::io::Result<()> {
    use g2_frostbite::ebx::{Link, Value};
    let pad = "  ".repeat(depth);
    match v {
        Value::Complex { ty, fields } => {
            writeln!(out, "{ty}")?;
            for (k, f) in fields {
                write!(out, "{pad}{k}: ")?;
                dump_value(out, p, names, f, depth + 1, seen)?;
            }
        }
        Value::Array(items) if items.is_empty() => writeln!(out, "[]")?,
        Value::Array(items) => {
            writeln!(out, "[{}]", items.len())?;
            for (i, item) in items.iter().enumerate() {
                write!(out, "{pad}{i}: ")?;
                dump_value(out, p, names, item, depth + 1, seen)?;
            }
        }
        Value::Link(Link::Null) => writeln!(out, "null")?,
        Value::Link(Link::External(i)) => match p.imports.get(*i) {
            Some((file, _)) if names.contains_key(file) => writeln!(out, "-> {}", names[file])?,
            Some((file, inst)) => writeln!(out, "-> {}/{}", g2_frostbite::hex(file), g2_frostbite::hex(inst))?,
            None => writeln!(out, "-> import {i}?")?,
        },
        Value::Link(Link::Internal(i)) => match p.instances.get(*i) {
            Some(inst) if !seen[*i] => {
                seen[*i] = true;
                write!(out, "#{i} ")?;
                dump_value(out, p, names, &inst.value, depth, seen)?;
            }
            Some(inst) => writeln!(out, "#{i} ({})", inst.value.ty().unwrap_or("?"))?,
            None => writeln!(out, "#{i}?")?,
        },
        Value::String(s) => writeln!(out, "{s:?}")?,
        Value::Bool(b) => writeln!(out, "{b}")?,
        Value::Int(i) => writeln!(out, "{i}")?,
        Value::Float(f) => writeln!(out, "{f}")?,
        Value::Guid(g) => writeln!(out, "guid {}", g2_frostbite::hex(g))?,
        Value::Sha1(h) => writeln!(out, "sha1 {}", g2_frostbite::hex(h))?,
    }
    Ok(())
}

fn load(path: Option<&String>) -> Result<Replay, String> {
    let path = path.ok_or(USAGE)?;
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Replay::decode(&bytes).map_err(|e| format!("{path}: {e:?}"))
}

fn verify(args: &[String]) -> Result<(), String> {
    let replay = load(args.first())?;
    let map = resolve(&replay.map)?;
    replay.check(&map, rules())?;
    let start = Instant::now();
    match verify_replay(&replay, map, rules()) {
        Ok(hash) => {
            println!(
                "ok: {} ticks, {} checkpoints, {} commands, final hash {hash:016x} ({:.2?})",
                replay.length_ticks,
                replay.hashes.len(),
                replay.commands.len(),
                start.elapsed()
            );
            Ok(())
        }
        Err(d) => Err(format!("DIVERGED at tick {}: expected {:016x}, got {:016x}", d.tick, d.expected, d.actual)),
    }
}

fn record_cmd(args: &[String]) -> Result<(), String> {
    let out = args.first().filter(|a| !a.starts_with("--")).ok_or(USAGE)?;
    let setup = ai_setup(&args[1..])?;
    let ticks = flag(&args[1..], "--ticks", 30 * 600u32)?;
    let (world, replay) = record(World::new(&setup, rules()), &setup, ticks, |_| {});
    std::fs::write(out, replay.encode()).map_err(|e| format!("{out}: {e}"))?;
    println!("wrote {out}: {ticks} ticks, final hash {:016x}", world.state_hash());
    print_economy(&world);
    Ok(())
}

fn bench(args: &[String]) -> Result<(), String> {
    let setup = ai_setup(args)?;
    let ticks = flag(args, "--ticks", 30 * 1800u32)?;
    let mut world = World::new(&setup, rules());
    let start = Instant::now();
    for _ in 0..ticks {
        world.step();
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "{ticks} ticks ({} min game time) in {secs:.3} s: {:.0} ticks/s, {:.0}x real time, {} entities at end",
        ticks / TICKS_PER_SECOND / 60,
        ticks as f64 / secs,
        ticks as f64 / secs / TICKS_PER_SECOND as f64,
        world.entities().count()
    );
    Ok(())
}

/// Where a level's artillery stands in its fights. For every faction pairing, both starts,
/// against Easy: every 2 seconds, for each of the probed player's guns out of its base (more
/// than 50 from every own building) while its line (armed non-artillery in the field) has a
/// visible enemy within 60, how far the gun stands behind the line's front: positive when the
/// gun is farther from the nearest visible enemy than the line's closest unit. Also how many
/// guns were built, how many ever left the base, and how many died.
fn artillery(args: &[String]) -> Result<(), String> {
    let probed = level(args.first().ok_or(USAGE)?)?;
    let map = resolve(&flag(args, "--map", "Crater Ridge".to_owned())?)?;
    let r = rules();
    let is_gun = |d: g2_sim::DefId| {
        let d = r.def(d);
        d.weapon_for(d.deploy.is_some()).is_some_and(|w| w.shell.is_some())
    };
    let (mut behind, mut samples, mut built, mut left, mut lost, mut wins) = (Vec::new(), 0u32, 0, 0, 0, 0);
    for fa in Faction::ALL {
        for fb in Faction::ALL {
            for seat in 0..2u8 {
                let me = PlayerId(seat);
                let mut players = vec![
                    PlayerSetup {
                        faction: fa,
                        starting_credits: START_CREDITS,
                        ai: Some(probed),
                        general: None,
                        team: 0,
                        start: None,
                        colour: None,
                    },
                    PlayerSetup {
                        faction: fb,
                        starting_credits: START_CREDITS,
                        ai: Some(AiLevel::Easy),
                        general: None,
                        team: 0,
                        start: None,
                        colour: None,
                    },
                ];
                if seat == 1 {
                    players.swap(0, 1);
                }
                let setup = MatchSetup { map: map.clone(), seed: 1, players, options: Default::default() };
                let mut w = World::new(&setup, r);
                let (mut guns, mut out) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
                while w.winner().is_none() && w.tick() < 20 * 60 * TICKS_PER_SECOND {
                    w.step();
                    for e in w.events() {
                        if let g2_sim::world::Event::Hit { killed: true, target, .. } = e
                            && guns.contains(target)
                        {
                            lost += 1;
                        }
                    }
                    if !w.tick().is_multiple_of(2 * TICKS_PER_SECOND) {
                        continue;
                    }
                    let vision = w.vision(me);
                    let enemies: Vec<_> = w
                        .entities()
                        .filter(|e| e.owner.is_some_and(|o| o != me) && vision.is_visible(e.pos))
                        .map(|e| e.pos)
                        .collect();
                    let buildings: Vec<_> = w
                        .entities()
                        .filter(|e| e.owner == Some(me) && r.def(e.def).is_building())
                        .map(|e| e.pos)
                        .collect();
                    let in_field = |p: g2_sim::Vec2| buildings.iter().all(|b| b.distance(p).to_f32() > 50.0);
                    let nearest =
                        |p: g2_sim::Vec2| enemies.iter().map(|q| q.distance(p).to_f32()).fold(f32::MAX, f32::min);
                    let mine: Vec<_> = w
                        .entities()
                        .filter(|e| {
                            e.owner == Some(me)
                                && r.def(e.def).weapon_for(e.deploy != g2_sim::entity::DeployState::Packed).is_some()
                                || e.owner == Some(me) && is_gun(e.def)
                        })
                        .collect();
                    for e in &mine {
                        if is_gun(e.def) {
                            guns.insert(e.id);
                            if in_field(e.pos) {
                                out.insert(e.id);
                            }
                        }
                    }
                    let front = mine
                        .iter()
                        .filter(|e| !is_gun(e.def) && in_field(e.pos))
                        .map(|e| nearest(e.pos))
                        .fold(f32::MAX, f32::min);
                    if front > 60.0 {
                        continue;
                    }
                    for g in mine.iter().filter(|e| is_gun(e.def) && in_field(e.pos)) {
                        samples += 1;
                        behind.push(nearest(g.pos) - front);
                    }
                }
                built += guns.len();
                left += out.len();
                wins += (w.winner() == Some(me)) as u32;
            }
        }
    }
    behind.sort_by(f32::total_cmp);
    let q = |f: f32| behind.get(((behind.len() as f32 - 1.0) * f) as usize).copied().unwrap_or(f32::NAN);
    let held = behind.iter().filter(|&&d| d > 5.0).count();
    println!(
        "{}: guns built {built}, left base {left}, lost {lost}; in fights {samples} samples, behind the front by p25/p50/p75 {:.0}/{:.0}/{:.0}, more than 5 behind {}%; wins {wins}/18",
        probed.name(),
        q(0.25),
        q(0.5),
        q(0.75),
        if samples == 0 { 0 } else { held * 100 / samples as usize }
    );
    Ok(())
}

fn summary(args: &[String]) -> Result<(), String> {
    let replay = load(args.first())?;
    let map = resolve(&replay.map)?;
    replay.check(&map, rules())?;
    let setup = MatchSetup { map, seed: replay.seed, players: replay.players.clone(), options: replay.options };
    let mut world = World::begin(&setup, rules(), replay.mission);
    for c in &replay.commands {
        world.schedule(c.clone());
    }
    while world.tick() < replay.length_ticks {
        world.step();
    }
    print_economy(&world);
    Ok(())
}

fn print_economy(world: &World) {
    for (i, p) in world.players().iter().enumerate() {
        let me = Some(PlayerId(i as u8));
        let count = |pred: &dyn Fn(&g2_sim::Def) -> bool| {
            world.entities().filter(|e| e.owner == me && pred(world.rules.def(e.def))).count()
        };
        println!(
            "  P{i} {:<22} {:<11} credits {:>6}  power {:>3}/{:<3}  buildings {:>2}  collectors {:>2}{}",
            p.faction.name(),
            p.general.map_or("", |g| world.rules.general(g).name),
            p.credits,
            p.power_drain,
            p.power_supply,
            count(&|d| d.is_building()),
            count(&|d| d.collector().is_some()),
            if p.defeated { "  DEFEATED" } else { "" }
        );
    }
}

/// How units get along on the move, for weighing local avoidance. `scenes`: staged groups on
/// Crater Ridge (open ground, past a building, through an idle group, two groups crossing
/// head-on and at right angles, a column through a gap between buildings, a group arriving
/// where another stands), every tick. `play`: Normal against Normal, every pairing from both
/// starts on `--map` (repeatable; default Crater Ridge, Tournament Desert, Alpine Assault and
/// Winding River), 15 minutes, every ground combat unit sampled each second. Default: both.
///
/// Collectors are left out (they pass through every unit by rule). A unit *touches* when
/// another's disc reaches into its own at all, *overlaps* when they are a quarter unit or
/// more inside each other, and overlaps *deeply* when their centres are closer than half the
/// sum of their radii. A unit is *stuck* when it has walked on a move (`stuck-am`: on a
/// packed attack-move with no target) for 5 s and covered less than its own radius, one count
/// per spell. A path's ratio is the distance walked over the straight line from where the
/// order found the unit to where it stopped; `clear` is when the scene's last unit stopped.
fn movement(args: &[String]) -> Result<(), String> {
    let what = args.first().map_or("all", String::as_str);
    if !matches!(what, "all" | "scenes" | "play") {
        return Err(USAGE.to_owned());
    }
    if what != "play" {
        movement_scenes();
    }
    if what != "scenes" {
        let mut names: Vec<String> = Vec::new();
        let mut it = args.iter().skip(1);
        while let Some(a) = it.next() {
            match a.as_str() {
                "--map" => names.push(it.next().ok_or("--map needs a name")?.clone()),
                _ => return Err(USAGE.to_owned()),
            }
        }
        if names.is_empty() {
            names = ["Crater Ridge", "zh:Tournament Desert", "gen:Alpine Assault", "zh:Winding River"]
                .map(str::to_owned)
                .to_vec();
        }
        movement_play(&names)?;
    }
    Ok(())
}

/// One staged scene: `statics` are buildings of seat 0, `idle` groups stand still, and each
/// of `groups` is ordered (all on the same tick) from where it stands to its target.
struct Scene {
    name: &'static str,
    statics: Vec<(g2_sim::DefId, (i64, i64))>,
    idle: Vec<(g2_sim::DefId, (i64, i64), u8)>,
    groups: Vec<Group>,
}

/// `count` units of `def` standing at `from`, sent to `to`.
type Group = (g2_sim::DefId, (i64, i64), u8, (i64, i64));

/// A unit's position once a second, and whether it was walking on a move and on an
/// attack-move with no target.
type Sample = (g2_sim::Vec2, bool, bool);

/// Touch, overlap and deep overlap between two ground units of radii `ra` and `rb`, `d` apart.
fn contact(d: f64, ra: f64, rb: f64) -> (bool, bool, bool) {
    let sum = ra + rb;
    (d < sum - 1.0 / 64.0, d < sum - 0.25, d < sum / 2.0)
}

fn movement_scenes() {
    use g2_rules::ids::*;
    use g2_sim::mission::{Difficulty, Force, Goal, Mission, MissionId, Objective, Side};
    let (tank, inf) = (EU_AEGIS, EU_RANGER);
    let scene = |name, statics, idle, groups| Scene { name, statics, idle, groups };
    let scenes = vec![
        scene("open, 5 infantry", vec![], vec![], vec![(inf, (110, 200), 5, (270, 200))]),
        scene("open, 9 tanks", vec![], vec![], vec![(tank, (110, 200), 9, (270, 200))]),
        scene("open, 16 infantry", vec![], vec![], vec![(inf, (110, 200), 16, (270, 200))]),
        scene("open, 16 tanks", vec![], vec![], vec![(tank, (110, 200), 16, (270, 200))]),
        scene(
            "past a building, 9 tanks",
            vec![(EU_FACTORY, (190, 200))],
            vec![],
            vec![(tank, (110, 200), 9, (270, 200))],
        ),
        scene(
            "past a building, 16 infantry",
            vec![(EU_FACTORY, (190, 200))],
            vec![],
            vec![(inf, (110, 200), 16, (270, 200))],
        ),
        scene("through 9 idle, 9 tanks", vec![], vec![(inf, (190, 200), 9)], vec![(tank, (110, 200), 9, (270, 200))]),
        scene(
            "crossing head-on, 9+9 tanks",
            vec![],
            vec![],
            vec![(tank, (110, 200), 9, (270, 200)), (tank, (270, 200), 9, (110, 200))],
        ),
        scene(
            "crossing head-on, 16+16 infantry",
            vec![],
            vec![],
            vec![(inf, (110, 200), 16, (270, 200)), (inf, (270, 200), 16, (110, 200))],
        ),
        scene(
            "crossing at right angles, 9+9 tanks",
            vec![],
            vec![],
            vec![(tank, (90, 200), 9, (250, 200)), (tank, (170, 120), 9, (170, 290))],
        ),
        scene(
            "column through a gap, 9 tanks",
            vec![(EU_FACTORY, (190, 183)), (EU_FACTORY, (190, 217))],
            vec![],
            vec![(tank, (110, 200), 9, (280, 200))],
        ),
        scene(
            "column through a gap, 16 infantry",
            vec![(EU_FACTORY, (190, 183)), (EU_FACTORY, (190, 217))],
            vec![],
            vec![(inf, (110, 200), 16, (280, 200))],
        ),
        scene("onto 16 idle, 9 tanks", vec![], vec![(inf, (250, 200), 16)], vec![(tank, (110, 200), 9, (250, 200))]),
    ];
    println!(
        "{:<36} {:>6} {:>6} {:>6} {:>6} {:>5} {:>6} {:>6} {:>6}",
        "scene", "clear", "touch%", "ovl%", "deep%", "stuck", "path", "worst", "rest"
    );
    let base = rules();
    for s in scenes {
        let mut forces = vec![Force::new(1, EU_CC, 370, 370)];
        forces.extend(s.statics.iter().map(|&(d, (x, y))| Force::new(0, d, x, y)));
        // Square blocks two units apart at the edges (a force's rings would start neighbours
        // touching), in whole world units as forces take them.
        let block = |d: g2_sim::DefId, (x, y): (i64, i64), n: u8| {
            let gap = (base.def(d).radius.to_f32() * 2.0).ceil() as i64 + 2;
            let side = (1..).find(|s| s * s >= n as i64).unwrap();
            (0..n as i64).map(move |k| {
                let (row, col) = (k / side, k % side);
                Force::new(0, d, x + (row - (side - 1) / 2) * gap, y + (col - (side - 1) / 2) * gap)
            })
        };
        forces.extend(s.idle.iter().flat_map(|&(d, at, n)| block(d, at, n)));
        forces.extend(s.groups.iter().flat_map(|&(d, at, n, _)| block(d, at, n)));
        let side = |faction| Side { faction, credits: 0, ai: None, general: None, builds: None };
        let mission = Mission {
            campaign: g2_sim::mission::Campaign::HalfPastZero,
            key: "movement",
            name: "Movement",
            map: "Crater Ridge",
            briefing: "",
            sides: Box::leak(vec![side(Faction::Eu), side(Faction::Gla)].into_boxed_slice()),
            forces: Box::leak(forces.into_boxed_slice()),
            objectives: Box::leak(
                vec![Objective { text: "", goal: Goal::Survive { ticks: 3_600 * TICKS_PER_SECOND } }]
                    .into_boxed_slice(),
            ),
            triggers: &[],
        };
        let r: &'static g2_sim::Rules =
            Box::leak(Box::new(g2_sim::Rules { missions: Box::leak(vec![mission].into_boxed_slice()), ..*base }));
        let setup = r.missions[0].setup(g2_rules::crater_ridge(), 1, None);
        let mut w = World::with_mission(&setup, r, MissionId(0), Difficulty::Normal);
        w.step();
        let units: Vec<_> =
            w.entities().filter(|e| e.owner == Some(PlayerId(0)) && r.def(e.def).is_unit()).map(|e| e.id).collect();
        let idle_count: usize = s.idle.iter().map(|g| g.2 as usize).sum();
        let mut next = idle_count;
        let mut moving = Vec::new();
        for &(_, _, n, (x, y)) in &s.groups {
            let group = units[next..next + n as usize].to_vec();
            next += n as usize;
            w.submit(
                PlayerId(0),
                g2_sim::CommandKind::Move { units: group.clone(), target: g2_sim::Vec2::from_int(x, y) },
            );
            moving.extend(group);
        }
        for _ in 0..g2_sim::world::INPUT_DELAY + 1 {
            w.step();
        }
        let pos = |w: &World, u| w.entity(u).unwrap().pos;
        let rad = |w: &World, u| r.def(w.entity(u).unwrap().def).radius.to_f32() as f64;
        let on_move = |w: &World, u| matches!(w.entity(u).unwrap().order, g2_sim::Order::Move { .. });
        let start: Vec<_> = moving.iter().map(|&u| pos(&w, u)).collect();
        let mut walked = vec![0f64; moving.len()];
        let mut stopped: Vec<Option<g2_sim::Vec2>> = vec![None; moving.len()];
        let mut history: Vec<Vec<(g2_sim::Vec2, bool)>> = vec![Vec::new(); moving.len()];
        let mut in_spell = vec![false; moving.len()];
        let (mut samples, mut touch, mut overlap, mut deep, mut stuck) = (0u64, 0u64, 0u64, 0u64, 0u32);
        let mut clear = None;
        let cap = 90 * TICKS_PER_SECOND;
        for t in 0..cap {
            let before: Vec<_> = moving.iter().map(|&u| pos(&w, u)).collect();
            w.step();
            for (k, &u) in moving.iter().enumerate() {
                let p = pos(&w, u);
                if stopped[k].is_none() {
                    walked[k] += p.distance(before[k]).to_f32() as f64;
                    if !on_move(&w, u) {
                        stopped[k] = Some(p);
                    }
                }
                history[k].push((p, on_move(&w, u)));
                let h = &history[k];
                let n = 5 * TICKS_PER_SECOND as usize;
                let held = h.len() > n
                    && h[h.len() - 1 - n..].iter().all(|s| s.1)
                    && h[h.len() - 1 - n].0.distance(p).to_f32() < rad(&w, u) as f32;
                if held && !in_spell[k] {
                    stuck += 1;
                }
                in_spell[k] = held;
            }
            let all: Vec<_> = units.iter().map(|&u| (pos(&w, u), rad(&w, u))).collect();
            for i in 0..all.len() {
                let (mut a, mut b, mut c) = (false, false, false);
                for j in 0..all.len() {
                    if i != j {
                        let (t, o, d) = contact(all[i].0.distance(all[j].0).to_f32() as f64, all[i].1, all[j].1);
                        (a, b, c) = (a || t, b || o, c || d);
                    }
                }
                samples += 1;
                touch += a as u64;
                overlap += b as u64;
                deep += c as u64;
            }
            if clear.is_none() && stopped.iter().all(Option::is_some) {
                clear = Some(t + 1);
            }
            if clear.is_some_and(|c| t + 1 >= c + 3 * TICKS_PER_SECOND) {
                break;
            }
        }
        let ratios: Vec<f64> = (0..moving.len())
            .filter_map(|k| {
                let end = stopped[k]?;
                let straight = start[k].distance(end).to_f32() as f64;
                (straight > 20.0).then(|| walked[k] / straight)
            })
            .collect();
        let mean = ratios.iter().sum::<f64>() / ratios.len().max(1) as f64;
        let worst = ratios.iter().copied().fold(0.0, f64::max);
        // Overlaps at rest: pairs a quarter unit or more inside each other, 3 s after the last stop.
        let all: Vec<_> = units.iter().map(|&u| (pos(&w, u), rad(&w, u))).collect();
        let mut rest = 0;
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                rest += contact(all[i].0.distance(all[j].0).to_f32() as f64, all[i].1, all[j].1).1 as u32;
            }
        }
        let pct = |n: u64| n as f64 * 100.0 / samples.max(1) as f64;
        println!(
            "{:<36} {:>6} {:>6.2} {:>6.2} {:>6.3} {:>5} {:>6.3} {:>6.3} {:>6}",
            s.name,
            clear.map_or("never".to_owned(), |c| format!("{:.1}", c as f64 / TICKS_PER_SECOND as f64)),
            pct(touch),
            pct(overlap),
            pct(deep),
            stuck,
            mean,
            worst,
            rest
        );
    }
}

/// The in-play half of `movement`, on `names` (one thread per map).
fn movement_play(names: &[String]) -> Result<(), String> {
    let maps = names.iter().map(|n| resolve(n)).collect::<Result<Vec<_>, _>>()?;
    let results: Vec<[u64; 6]> = std::thread::scope(|scope| {
        let handles: Vec<_> = maps.iter().map(|map| scope.spawn(move || movement_play_map(map))).collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!(
        "{:<24} {:>8} {:>7} {:>7} {:>7} {:>6} {:>8}",
        "map", "samples", "touch%", "ovl%", "deep%", "stuck", "stuck-am"
    );
    let mut total = [0u64; 6];
    for (name, r) in names.iter().zip(&results) {
        let pct = |n: u64| n as f64 * 100.0 / r[0].max(1) as f64;
        println!(
            "{name:<24} {:>8} {:>7.2} {:>7.2} {:>7.3} {:>6} {:>8}",
            r[0],
            pct(r[1]),
            pct(r[2]),
            pct(r[3]),
            r[4],
            r[5]
        );
        for k in 0..6 {
            total[k] += r[k];
        }
    }
    let pct = |n: u64| n as f64 * 100.0 / total[0].max(1) as f64;
    println!(
        "{:<24} {:>8} {:>7.2} {:>7.2} {:>7.3} {:>6} {:>8}",
        "all",
        total[0],
        pct(total[1]),
        pct(total[2]),
        pct(total[3]),
        total[4],
        total[5]
    );
    Ok(())
}

/// Samples, touching, overlapping, deeply overlapping, stuck on a move, and stuck on an
/// attack-move with nothing engaged, over every pairing from both starts on `map`.
fn movement_play_map(map: &g2_sim::MapDef) -> [u64; 6] {
    let r = rules();
    let mut out = [0u64; 6];
    for fa in Faction::ALL {
        for fb in Faction::ALL {
            for swap in [false, true] {
                let player = |faction| PlayerSetup {
                    faction,
                    starting_credits: START_CREDITS,
                    ai: Some(AiLevel::Hard),
                    general: None,
                    team: 0,
                    start: None,
                    colour: None,
                };
                let mut players = vec![player(fa), player(fb)];
                if swap {
                    players.swap(0, 1);
                }
                let mut w =
                    World::new(&MatchSetup { map: map.clone(), seed: 1, players, options: Default::default() }, r);
                // Per unit: its last six one-second samples and whether it is in a stuck spell
                // (on a move, on an attack-move).
                let mut seen: std::collections::BTreeMap<g2_sim::EntityId, (Vec<Sample>, bool, bool)> =
                    std::collections::BTreeMap::new();
                while w.winner().is_none() && w.tick() < 15 * 60 * TICKS_PER_SECOND {
                    w.step();
                    if !w.tick().is_multiple_of(TICKS_PER_SECOND) {
                        continue;
                    }
                    // Collectors pass through every unit by rule (no pushing either way), so
                    // contacts with them say nothing about how units get along.
                    let ground: Vec<_> = w
                        .entities()
                        .filter(|e| {
                            let d = r.def(e.def);
                            d.is_unit() && !d.flies() && d.collector().is_none() && e.inside.is_none()
                        })
                        .collect();
                    for e in &ground {
                        let d = r.def(e.def);
                        if d.weapon_for(e.deploy != g2_sim::entity::DeployState::Packed).is_none() {
                            continue;
                        }
                        let (ra, mut flags) = (d.radius.to_f32() as f64, (false, false, false));
                        for o in &ground {
                            if o.id != e.id {
                                let (t, ov, dp) = contact(
                                    e.pos.distance(o.pos).to_f32() as f64,
                                    ra,
                                    r.def(o.def).radius.to_f32() as f64,
                                );
                                flags = (flags.0 || t, flags.1 || ov, flags.2 || dp);
                            }
                        }
                        out[0] += 1;
                        out[1] += flags.0 as u64;
                        out[2] += flags.1 as u64;
                        out[3] += flags.2 as u64;
                        let mv = matches!(e.order, g2_sim::Order::Move { .. });
                        // A deployed gun keeps its attack-move while it fires: not walking.
                        let am = e.deploy == g2_sim::entity::DeployState::Packed
                            && matches!(e.order, g2_sim::Order::AttackMove { engaged: None, dest, .. } if dest != e.pos);
                        let entry = seen.entry(e.id).or_default();
                        entry.0.push((e.pos, mv, am));
                        if entry.0.len() > 6 {
                            entry.0.remove(0);
                        }
                        let h = &entry.0;
                        let short = h.len() == 6 && h[0].0.distance(e.pos).to_f32() < d.radius.to_f32();
                        let held_mv = short && h.iter().all(|s| s.1);
                        let held_am = short && h.iter().all(|s| s.2);
                        out[4] += (held_mv && !entry.1) as u64;
                        out[5] += (held_am && !entry.2) as u64;
                        (entry.1, entry.2) = (held_mv, held_am);
                    }
                }
            }
        }
    }
    out
}

/// The index a browser build lists its maps from (`g2_maps::INDEX`); Crater Ridge is built in.
fn map_index() -> Result<(), String> {
    let maps = g2_maps::skirmish_maps(&g2_maps::vendored_root());
    print!("{}", g2_maps::index_text(&maps[1..]));
    Ok(())
}

/// Hard against Hard with the same side on both seats, so that only the seat and the map differ:
/// every side on every `--map` (repeatable; default Crater Ridge) for each of `--seeds` (`1..5` is one
/// to five), 40 minutes at most, `--jobs` at a time (default 2). With `--log` each match is written down as it
/// ends and not played again, so a long series can be stopped and taken up.
///
/// A match between computers hardly depends on its seed: many come out the same to the second for every one.
/// So take many maps rather than many seeds, or repeats pass for evidence.
fn seats(args: &[String]) -> Result<(), String> {
    const CAP: u32 = 40 * 60 * TICKS_PER_SECOND;
    let mut names = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if a == "--map" {
            names.push(args.get(i + 1).ok_or("--map needs a name")?.clone());
        }
    }
    if names.is_empty() {
        names.push("Crater Ridge".to_owned());
    }
    let seeds: String = flag(args, "--seeds", "1..1".to_owned())?;
    let bounds = seeds.split_once("..").and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)));
    let (first, last) = bounds.ok_or("--seeds needs two numbers, as in 1..5")?;
    let jobs: usize = flag(args, "--jobs", 2usize)?;
    let log: String = flag(args, "--log", String::new())?;
    let known = if log.is_empty() { String::new() } else { std::fs::read_to_string(&log).unwrap_or_default() };
    let key = |name: &str, side: Faction, seed: u64| format!("{name}\t{side:?}\t{seed}\t");
    let matches: Vec<(usize, Faction, u64)> = (first..=last)
        .flat_map(|seed| Faction::ALL.map(|side| (side, seed)))
        .flat_map(|(side, seed)| (0..names.len()).map(move |m| (m, side, seed)))
        .collect();
    let maps = &names.iter().map(|n| resolve(n)).collect::<Result<Vec<_>, _>>()?;
    let todo: Vec<_> = matches
        .iter()
        .filter(|&&(m, side, seed)| !known.lines().any(|l| l.starts_with(&key(&names[m], side, seed))))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(known);
    std::thread::scope(|s| {
        for _ in 0..jobs.clamp(1, 16) {
            s.spawn(|| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&&(m, side, seed)) = todo.get(k) else { return };
                    let player = PlayerSetup {
                        faction: side,
                        starting_credits: START_CREDITS,
                        ai: Some(AiLevel::Hard),
                        general: None,
                        team: 0,
                        start: None,
                        colour: None,
                    };
                    let players = vec![player.clone(), player];
                    let setup = MatchSetup { map: maps[m].clone(), seed, players, options: Default::default() };
                    let mut w = World::new(&setup, rules());
                    while w.winner().is_none() && w.tick() < CAP {
                        w.step();
                    }
                    let won = w.winner().map_or("-".to_owned(), |p| p.0.to_string());
                    let line = format!("{}{won}\t{}\n", key(&names[m], side, seed), w.tick() / TICKS_PER_SECOND);
                    let mut done = done.lock().unwrap();
                    done.push_str(&line);
                    if !log.is_empty() {
                        let file = std::fs::OpenOptions::new().create(true).append(true).open(&log);
                        file.and_then(|mut f| f.write_all(line.as_bytes())).expect("the log can be written");
                    }
                }
            });
        }
    });
    let done = done.into_inner().unwrap();
    println!(
        "{:<24} {:>6} {:>6} {:>9}  {:>6} {:>6} {:>6}  by side (first-second-undecided)",
        "map", "first", "second", "undecided", "short", "median", "long"
    );
    let mut all = [0u32; 3];
    for (m, name) in names.iter().enumerate() {
        let mut sides = [[0u32; 3]; Faction::ALL.len()];
        let mut lengths = Vec::new();
        for &(_, side, seed) in matches.iter().filter(|k| k.0 == m) {
            let key = key(name, side, seed);
            let Some(line) = done.lines().find_map(|l| l.strip_prefix(&key)) else { continue };
            let (won, seconds) = line.split_once('\t').ok_or("a broken line in the log")?;
            sides[side as usize][match won {
                "0" => 0,
                "1" => 1,
                _ => 2,
            }] += 1;
            if won != "-" {
                lengths.push(seconds.parse::<u32>().map_err(|e| e.to_string())?);
            }
        }
        lengths.sort();
        let sum = [0, 1, 2].map(|k| sides.iter().map(|s| s[k]).sum::<u32>());
        (0..3).for_each(|k| all[k] += sum[k]);
        let at = |k: usize| lengths.get(k).copied().unwrap_or(0);
        let by: Vec<String> = Faction::ALL
            .iter()
            .map(|&f| (f, sides[f as usize]))
            .map(|(f, [a, b, c])| format!("{f:?} {a}-{b}-{c}"))
            .collect();
        println!(
            "{name:<24} {:>6} {:>6} {:>9}  {:>6} {:>6} {:>6}  {}",
            sum[0],
            sum[1],
            sum[2],
            at(0),
            at(lengths.len() / 2),
            at(lengths.len().max(1) - 1),
            by.join(", ")
        );
    }
    println!("{:<24} {:>6} {:>6} {:>9}", "all", all[0], all[1], all[2]);
    Ok(())
}

/// What maps are like, a line each: size, how far apart the first two starts are as the crow flies and on
/// foot, the first start's nearest supplies, all supplies and buildings to capture, the share of the map one can
/// walk on and that nothing lies in 12 units of, and spots a war factory may stand on within 60 of
/// each of the two starts, tried 6 apart.
fn figures(args: &[String]) -> Result<(), String> {
    use g2_sim::{Angle, Vec2, nav::Grid};
    println!(
        "{:<26} {:>9} {:>5} {:>5} {:>15} {:>5} {:>7} {:>4} {:>6} {:>5} {:>5} {:>9} {:>14}",
        "map",
        "size",
        "apart",
        "walk",
        "near supplies",
        "piles",
        "worth",
        "tech",
        "houses",
        "free%",
        "open%",
        "sites",
        "ways"
    );
    for name in args {
        let map = resolve(name)?;
        let [a, b, ..] = map.spawns[..] else { return Err(format!("{name} is no map for a skirmish")) };
        let grid = Grid::new(map.width, map.height, &[], &map.terrain);
        let walk = |from: Vec2, to: Vec2| {
            let way = grid.find(from, to, |c| c.distance(to).to_f32() < 3.0).unwrap_or_default();
            let line: Vec<Vec2> = std::iter::once(from).chain(way).collect();
            line.windows(2).map(|w| w[0].distance(w[1]).to_f32()).sum::<f32>()
        };
        let mut near: Vec<i32> = map.supply_piles.iter().map(|p| p.0.distance(a).to_f32() as i32).collect();
        near.sort();
        let cells: Vec<(i32, i32)> = (0..grid.h).flat_map(|y| (0..grid.w).map(move |x| (x, y))).collect();
        let free = cells.iter().filter(|c| !grid.blocked(c.0, c.1)).count();
        let clear = |v: i32, n: i32| v >= 6 && v + 6 < n;
        let open = cells.iter().filter(|&&(x, y)| clear(x, grid.w) && clear(y, grid.h));
        let open = open.filter(|&&(x, y)| !grid.any_blocked_in((x - 6, y - 6), (x + 6, y + 6))).count();
        let players = [Faction::Eu; 2].map(|faction| PlayerSetup {
            faction,
            starting_credits: START_CREDITS,
            ai: None,
            general: None,
            team: 0,
            start: None,
            colour: None,
        });
        let w = World::new(
            &MatchSetup { map: map.clone(), seed: 1, players: players.to_vec(), options: Default::default() },
            rules(),
        );
        let sites = |s: Vec2| {
            let spots = (-10..=10).flat_map(|y| (-10..=10).map(move |x| Vec2::from_int(x * 6, y * 6)));
            let spots = spots.filter(|p| p.length().to_f32() <= 60.0);
            spots.filter(|&p| w.check_placement(g2_rules::ids::EU_FACTORY, s + p, Angle(0)).is_ok()).count()
        };
        let ways: Vec<String> = (map.ways.iter().filter(|w| w.to == 0))
            .map(|w| {
                format!(
                    "{}:{:.0}>{:.0}",
                    w.points.len(),
                    w.points[0].distance(b).to_f32(),
                    w.points[w.points.len() - 1].distance(a).to_f32()
                )
            })
            .collect();
        println!(
            "{name:<26} {:>9} {:>5.0} {:>5.0} {:>15} {:>5} {:>7} {:>4} {:>6} {:>5} {:>5} {:>9} {:>14}",
            format!("{:.0}x{:.0}", map.width.to_f32(), map.height.to_f32()),
            a.distance(b).to_f32(),
            walk(a, b),
            near.iter().take(4).map(|n| n.to_string()).collect::<Vec<_>>().join(","),
            map.supply_piles.len(),
            map.supply_piles.iter().map(|p| p.1).sum::<i64>(),
            map.tech.len(),
            map.civilians.len(),
            free * 100 / cells.len(),
            open * 100 / cells.len(),
            format!("{}/{}", sites(a), sites(b)),
            ways.join(" ")
        );
    }
    Ok(())
}

/// Writes a map from above to the standard output as a PPM picture, two pixels to a world unit: the ground
/// lit from the upper left, what nobody can walk on dark, supplies yellow, buildings to capture blue, houses
/// white, starts red, and the ways to the first start.
fn chart(args: &[String]) -> Result<(), String> {
    let map = resolve(args.first().ok_or(USAGE)?)?;
    let (w, h) = (map.width.floor_int() * 2, map.height.floor_int() * 2);
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    let at = |x: i64, y: i64| g2_sim::Vec2::new(g2_sim::Fx::from_ratio(x, 2), g2_sim::Fx::from_ratio(y, 2));
    let line = |p: g2_sim::Vec2, a: g2_sim::Vec2, b: g2_sim::Vec2| {
        let [p, a, b] = [p, a, b].map(|v| (v.x.to_f32(), v.y.to_f32()));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
        (p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dy * t)
    };
    for y in 0..h {
        for x in 0..w {
            let p = at(x, y);
            let near = |q: g2_sim::Vec2, r: f32| p.distance(q).to_f32() < r;
            let z = |dx: i64, dy: i64| map.heights.ground(map.clamp(at(x + dx * 4, y + dy * 4))).to_f32();
            let light = 150.0 + z(0, 0) * 5.0 + (z(-1, -1) - z(1, 1)) * -9.0;
            let mut c = [light, light * 0.86, light * 0.6];
            if !map.walkable(p) {
                c = if map.wet(p) { [40.0, 110.0, 130.0] } else { c.map(|v| v * 0.45) };
            } else if map.bridges.iter().any(|b| line(p, b.a, b.b) * 2.0 < b.width.to_f32()) {
                c = [200.0; 3];
            }
            for way in map.ways.iter().filter(|w| w.to == 0) {
                if way.points.windows(2).any(|s| line(p, s[0], s[1]) < 0.8) {
                    c = [[255.0, 120.0, 40.0], [60.0, 220.0, 120.0], [200.0, 90.0, 255.0]][way.side as usize];
                }
            }
            if map.civilians.iter().any(|c| c.distance(p).to_f32() <= 0.0) {
                c = [245.0; 3];
            }
            if map.supply_piles.iter().any(|s| near(s.0, if s.1 >= 30_000 { 6.0 } else { 3.5 })) {
                c = [255.0, 220.0, 0.0];
            }
            if map.tech.iter().any(|t| near(t.at, 5.0)) {
                c = [40.0, 120.0, 255.0];
            }
            if map.spawns.iter().any(|&s| near(s, 10.0)) {
                c = [230.0, 20.0, 20.0];
            }
            out.extend(c.map(|v| v.clamp(0.0, 255.0) as u8));
        }
    }
    std::io::stdout().write_all(&out).map_err(|e| e.to_string())
}

/// Makes the random maps of a row of seeds and says how that went.
fn random(args: &[String]) -> Result<(), String> {
    use g2_maps::random::Recipe;
    let number = |i: usize| args.get(i).and_then(|v| v.parse::<u64>().ok()).ok_or(USAGE);
    let (first, count) = (number(0)?, number(1)?);
    let (mut times, mut misses) = (Vec::new(), std::collections::BTreeMap::new());
    let (mut scenes, mut most) = (std::collections::BTreeMap::new(), 0);
    let mut again = 0;
    for seed in first..first + count {
        let start = Instant::now();
        let made = Recipe::new(seed).make()?;
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        *scenes.entry(format!("{:?}", made.scene)).or_insert(0) += 1;
        most = most.max(made.misses.len());
        again += usize::from(!made.misses.is_empty());
        made.misses.iter().for_each(|m| *misses.entry(format!("{m:?}")).or_insert(0) += 1);
        if count <= 12 {
            println!(
                "{}  {:?} {:?}, fingerprint {:016x}, after {:?}",
                made.def.name,
                made.scene,
                made.mood,
                made.def.fingerprint(),
                made.misses
            );
        }
    }
    times.sort_by(f64::total_cmp);
    println!("{count} maps: {scenes:?}");
    println!("{again} took more than one attempt, {} at most; what was wrong: {misses:?}", most + 1);
    println!("{:.0} ms a map (median), {:.0} ms the slowest", times[times.len() / 2], times[times.len() - 1]);
    Ok(())
}
