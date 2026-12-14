//! Convert time-aligned speech segments and speaker turns to utterances.
//! Finite timestamps are expected, as in JSON output and the existing STT pipeline.
use std::{cmp::Ordering, collections::BTreeMap};

const MAX_GAP: f64 = 1.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Segment { pub start: f64, pub end: f64, pub text: String }
#[derive(Clone, Debug, PartialEq)]
pub struct Turn { pub start: f64, pub end: f64, pub speaker: i64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Utterance { pub start: f64, pub end: f64, pub speaker: Option<i64>, pub text: String }

/// Mirrors the previous Python implementation, including tie order and gap boundary.
pub fn assign_speakers(segments: &[Segment], turns: &[Turn], merge_adjacent: bool) -> Vec<Utterance> {
    let mut segs: Vec<_> = segments.iter().collect();
    let mut trns: Vec<_> = turns.iter().collect();
    segs.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(Ordering::Equal));
    trns.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(Ordering::Equal));
    let mut out: Vec<Utterance> = Vec::new();
    let mut previous = None;
    for seg in segs {
        let mut overlap: BTreeMap<i64, f64> = BTreeMap::new();
        for t in &trns {
            let amount = seg.end.min(t.end) - seg.start.max(t.start);
            if amount > 0.0 { *overlap.entry(t.speaker).or_insert(0.0) += amount; }
        }
        // BTreeMap's ascending speaker order makes equal scores keep the lower ID.
        let mut best = None;
        for (&speaker, &amount) in &overlap {
            if best.map_or(true, |(_, best_amount)| amount > best_amount) {
                best = Some((speaker, amount));
            }
        }
        let speaker = best.map(|(id, _)| id).or(previous);
        previous = speaker;
        if let Some(last) = out.last_mut() {
            if merge_adjacent && last.speaker == speaker && seg.start - last.end <= MAX_GAP {
                last.text.push(' ');
                last.text.push_str(&seg.text);
                last.end = last.end.max(seg.end);
                continue;
            }
        }
        out.push(Utterance { start: seg.start, end: seg.end, speaker, text: seg.text.clone() });
    }
    out
}
