use std::collections::HashSet;

use crate::decision::{Decision, Weave};
use crate::synth::{FieldId, FrameTruth};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvalError {
    LengthMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseLock {
    pub segment: usize,
    pub frames: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub frames: usize,
    pub kept: usize,
    pub weave_mismatches: usize,
    pub combed_kept: usize,
    pub orphan_frames: usize,
    pub duplicate_outputs: usize,
    pub lost_sources: usize,
    pub phase_locks: Vec<PhaseLock>,
}

fn partner(truth: &[FrameTruth], index: usize, weave: Weave) -> Option<FieldId> {
    match weave {
        Weave::Current => Some(truth[index].second),
        Weave::Previous => index.checked_sub(1).map(|i| truth[i].second),
    }
}

fn phase_locks(truth: &[FrameTruth], decisions: &[Decision]) -> Vec<PhaseLock> {
    let mut locks = Vec::new();
    let mut start = 0;
    while start < truth.len() {
        let segment = truth[start].segment;
        let end = start
            + truth[start..]
                .iter()
                .take_while(|t| t.segment == segment)
                .count();
        if truth[start].phase.is_some() {
            let trailing_correct = (start..end)
                .rev()
                .take_while(|&i| decisions[i].phase == truth[i].phase)
                .count();
            locks.push(PhaseLock {
                segment,
                frames: (trailing_correct > 0).then(|| end - start - trailing_correct),
            });
        }
        start = end;
    }
    locks
}

pub fn evaluate(truth: &[FrameTruth], decisions: &[Decision]) -> Result<Report, EvalError> {
    if truth.len() != decisions.len() {
        return Err(EvalError::LengthMismatch);
    }

    let mut weave_mismatches = 0;
    let mut combed_kept = 0;
    let mut orphan_frames = 0;
    let mut kept = 0;
    let mut duplicate_outputs = 0;
    let mut last_kept: Option<FieldId> = None;
    let mut kept_sources = HashSet::new();

    for (i, (t, d)) in truth.iter().zip(decisions).enumerate() {
        if t.orphan {
            orphan_frames += 1;
        } else {
            if d.weave != t.weave {
                weave_mismatches += 1;
            }
            let combed = partner(truth, i, d.weave).is_none_or(|p| !p.same_picture(&t.first));
            if combed && !d.drop {
                combed_kept += 1;
            }
        }
        if !d.drop {
            kept += 1;
            kept_sources.insert((t.first.scene, t.first.source));
            if last_kept == Some(t.first) {
                duplicate_outputs += 1;
            }
            last_kept = Some(t.first);
        }
    }

    let all_sources: HashSet<_> = truth
        .iter()
        .map(|t| (t.first.scene, t.first.source))
        .collect();

    Ok(Report {
        frames: truth.len(),
        kept,
        weave_mismatches,
        combed_kept,
        orphan_frames,
        duplicate_outputs,
        lost_sources: all_sources.difference(&kept_sources).count(),
        phase_locks: phase_locks(truth, decisions),
    })
}
