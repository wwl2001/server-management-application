use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum TpsState {
    #[default]
    Pending,
    Ok,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStats {
    pub running: bool,
    pub memory_used_mb: u64,
    pub memory_limit_mb: u32,
    pub players: Vec<String>,
    pub player_count: u32,
    pub max_players: Option<u32>,
    pub tps_1m: Option<f64>,
    pub tps_5m: Option<f64>,
    pub tps_15m: Option<f64>,
    pub mspt_avg: Option<f64>,
    pub tps_state: TpsState,
}

#[derive(Debug, Default)]
pub struct StatsTracker {
    pub players: Vec<String>,
    pub max_players: Option<u32>,
    pub tps_1m: Option<f64>,
    pub tps_5m: Option<f64>,
    pub tps_15m: Option<f64>,
    pub mspt_avg: Option<f64>,
    pub server_ready: bool,
    expect_tps_numbers: bool,
}

impl StatsTracker {
    /// Returns true when this line produced a TPS or MSPT sample.
    pub fn ingest(&mut self, line: &str) -> bool {
        let plain = strip_minecraft_formatting(line);
        if !self.server_ready && is_server_ready(&plain) {
            self.server_ready = true;
        }

        if self.expect_tps_numbers {
            self.expect_tps_numbers = false;
            if let Some((t1, t5, t15)) = windows_from_numbers(&numbers_in(&plain)) {
                self.set_tps(t1, t5, t15);
                return true;
            }
        }

        if let Some(name) = capture_join(&plain) {
            if !self.players.iter().any(|p| p.eq_ignore_ascii_case(&name)) {
                self.players.push(name);
            }
            return false;
        }
        if let Some(name) = capture_leave(&plain) {
            self.players
                .retain(|p| !p.eq_ignore_ascii_case(&name));
            return false;
        }

        if let Some((count, max, names)) = capture_list(&plain) {
            self.max_players = Some(max);
            if let Some(list) = names {
                self.players = list;
            } else if count == 0 {
                self.players.clear();
            }
            return false;
        }

        if plain.to_ascii_lowercase().contains("tps from last") {
            let after = numbers_after_colon(&plain);
            if let Some((t1, t5, t15)) = windows_from_numbers(&after) {
                self.set_tps(t1, t5, t15);
                return true;
            }
            self.expect_tps_numbers = true;
            return false;
        }

        if let Some((mspt, tps)) = capture_forge_tick(&plain) {
            self.mspt_avg = Some(mspt);
            self.tps_1m = Some(tps);
            return true;
        }

        if let Some(mspt) = capture_mspt(&plain) {
            self.mspt_avg = Some(mspt);
            return true;
        }

        false
    }

    fn set_tps(&mut self, t1: f64, t5: f64, t15: f64) {
        self.tps_1m = Some(t1);
        self.tps_5m = Some(t5);
        self.tps_15m = Some(t15);
    }

    pub fn snapshot(
        &self,
        running: bool,
        memory_used_mb: u64,
        memory_limit_mb: u32,
        tps_unsupported: bool,
    ) -> RuntimeStats {
        let tps_state = if self.tps_1m.is_some() {
            TpsState::Ok
        } else if tps_unsupported {
            TpsState::Unsupported
        } else {
            TpsState::Pending
        };
        RuntimeStats {
            running,
            memory_used_mb,
            memory_limit_mb,
            player_count: self.players.len() as u32,
            max_players: self.max_players,
            players: self.players.clone(),
            tps_1m: self.tps_1m,
            tps_5m: self.tps_5m,
            tps_15m: self.tps_15m,
            mspt_avg: self.mspt_avg,
            tps_state,
        }
    }
}

fn strip_minecraft_formatting(line: &str) -> String {
    // Remove §x and some ANSI leftover asterisks used by Paper TPS output.
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '§' && i + 1 < chars.len() {
            i += 2;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out.replace('*', "")
}

fn capture_join(line: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)([A-Za-z0-9_]{1,16}) joined the game").unwrap()
    });
    re.captures(line)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
}

fn capture_leave(line: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)([A-Za-z0-9_]{1,16}) left the game").unwrap()
    });
    re.captures(line)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_string()))
}

fn capture_list(line: &str) -> Option<(u32, u32, Option<Vec<String>>)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"(?i)There are (\d+) of a max of (\d+) players online:?\s*(.*)$",
        )
        .unwrap()
    });
    let caps = re.captures(line)?;
    let count: u32 = caps.get(1)?.as_str().parse().ok()?;
    let max: u32 = caps.get(2)?.as_str().parse().ok()?;
    let rest = caps.get(3).map(|m| m.as_str().trim()).unwrap_or("");
    let names = if rest.is_empty() {
        if count == 0 {
            Some(Vec::new())
        } else {
            None
        }
    } else {
        Some(
            rest.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        )
    };
    Some((count, max, names))
}

fn is_server_ready(line: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)Done \([0-9.]+s\)!").unwrap());
    re.is_match(line)
}

fn numbers_in(text: &str) -> Vec<f64> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[0-9]+(?:\.[0-9]+)?").unwrap());
    re.find_iter(text)
        .filter_map(|m| m.as_str().parse::<f64>().ok())
        .filter(|n| *n <= 20.0)
        .collect()
}

fn numbers_after_colon(line: &str) -> Vec<f64> {
    match line.split_once(':') {
        Some((_, rest)) => numbers_in(rest),
        None => Vec::new(),
    }
}

/// Last three samples are 1m / 5m / 15m for Paper (3 or 4) and Spark (5).
fn windows_from_numbers(vals: &[f64]) -> Option<(f64, f64, f64)> {
    if vals.len() < 3 {
        return None;
    }
    let n = vals.len();
    Some((
        vals[n - 3].min(20.0),
        vals[n - 2].min(20.0),
        vals[n - 1].min(20.0),
    ))
}

fn capture_mspt(line: &str) -> Option<f64> {
    static RE_TRIPLE: OnceLock<Regex> = OnceLock::new();
    static RE_SINGLE: OnceLock<Regex> = OnceLock::new();
    // Paper: MSPT (min/avg/max) from last 5s: 2.1, 3.4, 12.5
    let re_triple = RE_TRIPLE.get_or_init(|| {
        Regex::new(
            r"(?i)MSPT[^:]*:\s*[0-9]+(?:\.[0-9]+)?\s*,\s*([0-9]+(?:\.[0-9]+)?)\s*,\s*[0-9]+(?:\.[0-9]+)?",
        )
        .unwrap()
    });
    if let Some(caps) = re_triple.captures(line) {
        return caps.get(1)?.as_str().parse().ok();
    }
    let re_single = RE_SINGLE.get_or_init(|| {
        Regex::new(r"(?i)(?:MSPT|Mean tick time)[^0-9]*([0-9]+(?:\.[0-9]+)?)\s*ms").unwrap()
    });
    re_single
        .captures(line)
        .and_then(|c| c.get(1)?.as_str().parse().ok())
}

fn capture_forge_tick(line: &str) -> Option<(f64, f64)> {
    // Mean tick time: 2.4 ms. Mean TPS: 20.0
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"(?i)Mean tick time:\s*([0-9]+(?:\.[0-9]+)?)\s*ms\.?\s*Mean TPS:\s*([0-9]+(?:\.[0-9]+)?)",
        )
        .unwrap()
    });
    let caps = re.captures(line)?;
    let mspt: f64 = caps.get(1)?.as_str().parse().ok()?;
    let tps: f64 = caps.get(2)?.as_str().parse().ok()?;
    Some((mspt, tps.min(20.0)))
}

pub fn process_memory_mb(pid: u32) -> u64 {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut sys = System::new();
    let pid = Pid::from_u32(pid);
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid)
        .map(|p| p.memory() / (1024 * 1024))
        .unwrap_or(0)
}
