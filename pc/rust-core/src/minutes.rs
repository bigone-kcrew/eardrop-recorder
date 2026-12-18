//! Experimental Markdown/CSV rendering of synthetic, validated minutes data.
//! This is not yet connected to persisted user documents or the desktop UI.
use crate::merge::Utterance;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
struct Group {
    id: String,
    name: String,
}
#[derive(Clone, Debug, Default)]
struct Role {
    group: Option<String>,
    facilitator: bool,
}
#[derive(Clone, Debug, Default)]
struct Summary {
    summary: String,
    decisions: Vec<String>,
    todos: Vec<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Minutes {
    title: String,
    mode: String,
    start_iso: String,
    duration_s: f64,
    personal_style: String,
    utterances: Vec<Utterance>,
    markers: Vec<f64>,
    names: BTreeMap<i64, String>,
    info: BTreeMap<String, String>,
    groups: Vec<Group>,
    roles: BTreeMap<i64, Role>,
    summary: Option<Summary>,
}
fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_owned()
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
impl Minutes {
    /// Parse the equivalent in-memory fields of Python's Minutes dataclass.
    pub fn from_json(v: &Value) -> Result<Self, &'static str> {
        if !v.is_object() {
            return Err("minutes must be an object");
        }
        let utterances = v["utterances"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|u| {
                        Ok(Utterance {
                            start: u["start"].as_f64().ok_or("invalid utterance start")?,
                            end: u["end"].as_f64().ok_or("invalid utterance end")?,
                            speaker: u["speaker"].as_i64(),
                            text: u["text"].as_str().ok_or("invalid utterance text")?.into(),
                        })
                    })
                    .collect::<Result<Vec<_>, &'static str>>()
            })
            .transpose()?
            .unwrap_or_default();
        let markers = v["markers"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let names = v["speaker_names"]
            .as_object()
            .map(|a| {
                a.iter()
                    .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        let info = v["info"]
            .as_object()
            .map(|a| {
                a.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        let groups = v["groups"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|g| {
                        Some(Group {
                            id: g["id"].as_str()?.into(),
                            name: g["name"].as_str()?.into(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let roles = v["roles"]
            .as_object()
            .map(|a| {
                a.iter()
                    .filter_map(|(k, v)| {
                        Some((
                            k.parse().ok()?,
                            Role {
                                group: v["group"].as_str().map(str::to_owned),
                                facilitator: v["facilitator"].as_bool().unwrap_or(false),
                            },
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let summary = v.get("summary").filter(|v| v.is_object()).map(|s| Summary {
            summary: text(&s["summary"]),
            decisions: strings(&s["decisions"]),
            todos: strings(&s["todos"]),
        });
        Ok(Self {
            title: text(&v["title"]),
            mode: text(&v["mode"]),
            start_iso: text(&v["start_iso"]),
            duration_s: v["duration_s"].as_f64().unwrap_or(0.0),
            personal_style: text(&v["personal_style"]),
            utterances,
            markers,
            names,
            info,
            groups,
            roles,
            summary,
        })
    }
    fn personal(&self) -> bool {
        self.mode == "personal"
    }
    fn label(&self, speaker: Option<i64>) -> String {
        match speaker {
            None => "화자 미상".into(),
            Some(id) => self
                .names
                .get(&id)
                .filter(|s| !s.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| format!("화자 {id}")),
        }
    }
    fn group(&self, speaker: Option<i64>) -> Option<&Group> {
        let id = self.roles.get(&speaker?)?.group.as_ref()?;
        self.groups.iter().find(|g| &g.id == id)
    }
    fn role(&self, speaker: Option<i64>) -> &'static str {
        match speaker {
            None => "",
            Some(id) if self.roles.get(&id).map_or(false, |r| r.facilitator) => "간사",
            Some(_) => "참석자",
        }
    }
    fn layout(&self) -> bool {
        !self.groups.is_empty() || self.roles.values().any(|r| r.facilitator)
    }
    fn info(&self, key: &str) -> &str {
        self.info.get(key).map(String::as_str).unwrap_or("")
    }
}

fn clean(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '\r' | '\n' | '\t') {
            out.push(' ');
            continue;
        }
        if (c as u32 <= 8) || (0x0b..=0x1f).contains(&(c as u32)) || c == '\u{7f}' {
            continue;
        }
        if "\\`*_{}[]<>|#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
fn clean_block(s: &str, hard: bool) -> String {
    let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = normalized
        .split('\n')
        .map(|line| {
            let mut c = clean(line).trim().to_owned();
            let digits = c.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0 && matches!(c.as_bytes().get(digits), Some(b'.' | b')')) {
                c.insert(digits, '\\');
            }
            if let Some(first) = c.chars().next() {
                if (first == '-' || first == '+')
                    && c[first.len_utf8()..]
                        .chars()
                        .next()
                        .map_or(true, char::is_whitespace)
                {
                    c.insert(0, '\\');
                }
            }
            c
        })
        .collect();
    if hard && lines.len() > 1 {
        for i in 0..lines.len() - 1 {
            if !lines[i].is_empty() && !lines[i + 1].is_empty() {
                lines[i].push_str("  ");
            }
        }
    }
    lines.join("\n")
}
fn seconds(n: f64) -> u64 {
    n.max(0.0) as u64
}
fn fmt_time(n: f64) -> String {
    let s = seconds(n);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}
fn fmt_marker(n: f64) -> String {
    let s = seconds(n);
    if s >= 3600 {
        format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        fmt_time(n)
    }
}
fn fmt_duration(n: f64) -> String {
    let s = seconds(n);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
fn parse_start(s: &str) -> Option<NaiveDateTime> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|v| v.naive_local())
        .or_else(|| {
            chrono::DateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f%z")
                .ok()
                .map(|v| v.naive_local())
        })
        .or_else(|| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f").ok())
        .or_else(|| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f").ok())
        .or_else(|| NaiveDateTime::parse_from_str(&format!("{s}:00"), "%Y-%m-%dT%H:%M:%S").ok())
        .or_else(|| NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%S").ok())
        .or_else(|| {
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
        })
}
pub fn utterance_clock(start_iso: &str, offset_s: f64) -> Option<String> {
    let offset = Duration::try_seconds(i64::try_from(seconds(offset_s)).ok()?)?;
    let time = parse_start(start_iso)?.checked_add_signed(offset)?;
    Some(time.format("%H:%M:%S").to_string())
}

fn date_ko(s: &str) -> String {
    if let Some(t) = parse_start(s) {
        let week =
            ['월', '화', '수', '목', '금', '토', '일'][t.weekday().num_days_from_monday() as usize];
        format!(
            "{}년 {}월 {}일({week}) {}",
            t.year(),
            t.month(),
            t.day(),
            t.format("%H:%M")
        )
    } else {
        s.into()
    }
}
fn target(utts: &[Utterance], t: f64) -> Option<usize> {
    let mut order: Vec<usize> = (0..utts.len()).collect();
    order.sort_by(|&a, &b| {
        utts[a]
            .start
            .partial_cmp(&utts[b].start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    order
        .iter()
        .copied()
        .find(|&i| utts[i].start <= t && t < utts[i].end)
        .or_else(|| order.into_iter().find(|&i| utts[i].start >= t))
}
fn trim_character(c: char) -> bool {
    matches!(c, '\t'|'\n'|'\u{b}'|'\u{c}'|'\r'|'\u{1c}'..='\u{1f}'|' '| '\u{85}'|'\u{a0}'|'\u{1680}'|'\u{2000}'..='\u{200a}'|'\u{2028}'|'\u{2029}'|'\u{202f}'|'\u{205f}'|'\u{3000}'|'\u{feff}')
}
fn names(m: &Minutes, speakers: &[i64]) -> String {
    if speakers.is_empty() {
        "없음".into()
    } else {
        speakers
            .iter()
            .map(|s| clean(&m.label(Some(*s))))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn render_md(m: &Minutes) -> String {
    let mut out = Vec::<String>::new();
    let title = m.info("title");
    let title = if title.is_empty() { &m.title } else { title };
    let title = clean(title);
    out.push(format!(
        "# {}",
        if title.is_empty() {
            "제목 없음"
        } else {
            &title
        }
    ));
    out.push("".into());
    let speakers: Vec<i64> = m
        .utterances
        .iter()
        .filter_map(|u| u.speaker)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !m.start_iso.is_empty() {
        out.push(format!("- 날짜: {}", clean(&date_ko(&m.start_iso))));
    }
    out.push(format!("- 길이: {}", fmt_duration(m.duration_s)));
    out.push(format!(
        "- 구분: {}",
        if m.personal() {
            if m.personal_style == "lecture" {
                "강연"
            } else {
                "음성 메모"
            }
        } else {
            "회의"
        }
    ));
    if !m.info("location").is_empty() {
        out.push(format!("- 장소: {}", clean(m.info("location"))));
    }
    let attendees: Vec<_> = m
        .info("attendees")
        .split([',', '\n'])
        .map(|s| s.trim_matches(trim_character))
        .filter(|s| !s.is_empty())
        .collect();
    if !attendees.is_empty() && !m.personal() {
        out.push(format!(
            "- 참석자(입력): {}",
            attendees
                .iter()
                .map(|s| clean(s))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !m.personal() {
        out.push(format!(
            "- 화자: {}",
            if speakers.is_empty() {
                "(없음)".into()
            } else {
                names(m, &speakers)
            }
        ));
    }
    if !m.personal() && m.layout() {
        if !m.groups.is_empty() {
            let mut parts: Vec<String> = m
                .groups
                .iter()
                .map(|g| {
                    let group: Vec<_> = speakers
                        .iter()
                        .copied()
                        .filter(|s| m.group(Some(*s)).is_some_and(|x| std::ptr::eq(x, g)))
                        .collect();
                    format!("{}({})", clean(&g.name), names(m, &group))
                })
                .collect();
            let loose: Vec<_> = speakers
                .iter()
                .copied()
                .filter(|s| m.group(Some(*s)).is_none())
                .collect();
            if !loose.is_empty() {
                parts.push(format!("소속 없음({})", names(m, &loose)));
            }
            out.push(format!("- 소속: {}", parts.join(" / ")));
        }
        let mut roles = Vec::new();
        for role in ["간사", "참석자"] {
            let who: Vec<_> = speakers
                .iter()
                .copied()
                .filter(|s| m.role(Some(*s)) == role)
                .collect();
            if !who.is_empty() {
                roles.push(format!("{role}({})", names(m, &who)));
            }
        }
        if !roles.is_empty() {
            out.push(format!("- 역할: {}", roles.join(" / ")));
        }
    }
    out.push("".into());
    if !m.info("memo").is_empty() {
        out.extend([
            "## 메모".into(),
            "".into(),
            clean_block(m.info("memo"), true),
            "".into(),
        ]);
    }
    if let Some(s) = &m.summary {
        out.extend([
            "## 요약".into(),
            "".into(),
            clean_block(&s.summary, false),
            "".into(),
            if m.personal() {
                "## 핵심 포인트".into()
            } else {
                "## 결정 사항".into()
            },
            "".into(),
        ]);
        if s.decisions.is_empty() {
            out.push("- (없음)".into());
        } else {
            out.extend(s.decisions.iter().map(|v| format!("- {}", clean(v))));
        }
        out.extend(["".into(), "## 할 일".into(), "".into()]);
        if s.todos.is_empty() {
            out.push("- (없음)".into());
        } else {
            out.extend(s.todos.iter().map(|v| format!("- [ ] {}", clean(v))));
        }
        out.push("".into());
    }
    if !m.markers.is_empty() {
        out.extend(["## ★ 표시한 구간".into(), "".into()]);
        let mut markers = m.markers.clone();
        markers.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for marker in markers {
            let mut line = format!("- ★ {}", fmt_marker(marker));
            if let Some(k) = target(&m.utterances, marker) {
                let t = m.utterances[k].text.trim();
                let mut snippet = t.chars().take(40).collect::<String>();
                if t.chars().count() > 40 {
                    snippet.push('…');
                }
                line.push(' ');
                line.push_str(&clean(&snippet));
            }
            out.push(line);
        }
        out.push("".into());
    }
    out.extend(["## 전체 전사".into(), "".into()]);
    if m.utterances.is_empty() {
        out.push("전사된 내용이 없습니다(무음이거나 인식된 말이 없음).".into());
    } else {
        for u in &m.utterances {
            let who = if m.personal() {
                String::new()
            } else {
                format!("**{}** ", clean(&m.label(u.speaker)))
            };
            out.push(format!("{who}[{}] {}", fmt_time(u.start), clean(&u.text)));
            out.push("".into());
        }
    }
    format!("{}\n", out.join("\n").trim_end())
}

fn cell(s: &str) -> String {
    let trimmed = s.trim_start_matches(trim_character);
    if matches!(s.chars().next(), Some('=' | '+' | '-' | '@' | '\t' | '\r'))
        || matches!(
            trimmed.chars().next(),
            Some('=' | '+' | '-' | '@' | '\t' | '\r')
        )
    {
        format!("'{s}")
    } else {
        s.into()
    }
}
fn csv_row(fields: Vec<String>) -> String {
    fields
        .into_iter()
        .map(|field| {
            let s = cell(&field);
            if s.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s
            }
        })
        .collect::<Vec<_>>()
        .join(",")
        + "\r\n"
}
pub fn render_csv(m: &Minutes) -> String {
    let personal = m.personal();
    let layout = !personal && m.layout();
    let header: Vec<&str> = if personal {
        vec!["날짜", "시작시각(경과)", "절대시각", "내용", "마커"]
    } else if layout {
        vec![
            "날짜",
            "시작시각(경과)",
            "절대시각",
            "화자",
            "소속",
            "역할",
            "내용",
            "마커",
        ]
    } else {
        vec!["날짜", "시작시각(경과)", "절대시각", "화자", "내용", "마커"]
    };
    let mut out = csv_row(header.into_iter().map(str::to_owned).collect());
    let starred: BTreeSet<_> = m
        .markers
        .iter()
        .filter_map(|t| target(&m.utterances, *t))
        .collect();
    for (i, u) in m.utterances.iter().enumerate() {
        let when = parse_start(&m.start_iso).and_then(|t| {
            let delta = i64::try_from(seconds(u.start))
                .ok()
                .and_then(Duration::try_seconds)?;
            t.checked_add_signed(delta)
        });
        let (day, clock) = if let Some(t) = when {
            (
                t.format("%Y-%m-%d").to_string(),
                t.format("%H:%M:%S").to_string(),
            )
        } else {
            (m.start_iso.clone(), String::new())
        };
        let mut row = vec![day, fmt_time(u.start), clock];
        if !personal {
            row.push(m.label(u.speaker));
        }
        if layout {
            row.push(
                m.group(u.speaker)
                    .map(|g| g.name.clone())
                    .unwrap_or_default(),
            );
            row.push(m.role(u.speaker).into());
        }
        row.push(u.text.clone());
        row.push(if starred.contains(&i) { "★" } else { "" }.into());
        out.push_str(&csv_row(row));
    }
    out
}
