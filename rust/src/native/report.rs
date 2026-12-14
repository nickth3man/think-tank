//! Typed view of the deliberation report the native window renders.
//!
//! The JSON document comes from [`crate::uireport`]; this module only re-shapes
//! it into something the presentation layer can read without stringly-typed
//! lookups. Domain artefacts reuse the exact types the loop produced, so a
//! renderer can never silently disagree with the stored run.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::schemas::{Challenge, Claim, Expansion, LateralIdea, Synthesis, SynthesisAttempt};

#[derive(Debug, Clone, Deserialize)]
pub struct Report {
    pub schema_version: u32,
    pub generated_at: String,
    pub run_id: String,
    pub source: Source,
    pub topic: String,
    pub outcome: Option<String>,
    #[serde(default)]
    pub config: Config,
    #[serde(default)]
    pub providers: Providers,
    pub formula: Formula,
    pub rounds: Vec<Round>,
    #[serde(rename = "final")]
    pub final_state: FinalState,
    pub evidence: Evidence,
    pub telemetry: Telemetry,
    #[serde(default)]
    pub state_fields: Vec<StateField>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    pub kind: String,
    pub scenario: Option<String>,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    #[serde(default)]
    pub alignment_threshold: f64,
    #[serde(default)]
    pub min_rounds: u32,
    #[serde(default)]
    pub max_rounds: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Providers {
    pub chat: Option<Provider>,
    pub embedding: Option<Provider>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Provider {
    pub name: String,
    #[serde(default)]
    pub default_model: String,
    #[serde(default)]
    pub model: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Formula {
    pub expression: String,
    pub semantic_explanation: String,
    pub opposition_explanation: String,
    pub resolution_note: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Round {
    pub round: u32,
    pub number: u32,
    pub score: f64,
    pub score_parts: ScoreParts,
    pub verdict: Verdict,
    pub artifacts: Artifacts,
    pub directive: Option<Expansion>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Artifacts {
    #[serde(default)]
    pub claims: Vec<Claim>,
    #[serde(default)]
    pub challenges: Vec<Challenge>,
    #[serde(default)]
    pub lateral_ideas: Vec<LateralIdea>,
    #[serde(default)]
    pub synthesis_attempts: Vec<SynthesisAttempt>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScoreParts {
    #[serde(default)]
    pub comparisons: Vec<Comparison>,
    pub semantic_alignment: f64,
    pub opposition_ratio: f64,
    pub challenge_resolution_rate: f64,
    #[serde(default)]
    pub weights: Weights,
    pub semantic_term: f64,
    pub opposition_term: f64,
    pub sum_before_clamp: f64,
    pub claim_count: usize,
    pub prior_claim_count: usize,
    pub challenge_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Weights {
    #[serde(default = "default_semantic_weight")]
    pub semantic: f64,
    #[serde(default = "default_opposition_weight")]
    pub opposition: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            semantic: default_semantic_weight(),
            opposition: default_opposition_weight(),
        }
    }
}

fn default_semantic_weight() -> f64 {
    0.8
}

fn default_opposition_weight() -> f64 {
    0.2
}

#[derive(Debug, Clone, Deserialize)]
pub struct Comparison {
    pub a: String,
    pub b: String,
    pub scope: String,
    pub cosine: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Verdict {
    pub kind: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub next_round: Option<u32>,
    #[serde(default)]
    pub rounds_taken: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FinalState {
    pub synthesis: Option<Synthesis>,
    pub rounds_taken: u32,
    pub alignment_score: f64,
    pub claims_total: usize,
    pub challenges_total: usize,
    pub lateral_ideas_total: usize,
    pub synthesis_attempts_total: usize,
    pub unresolved_challenges: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Evidence {
    pub text: String,
    #[serde(default)]
    pub documents: Vec<EvidenceDoc>,
    #[serde(default)]
    pub top_k: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EvidenceDoc {
    pub id: String,
    pub text: String,
    pub similarity: f64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Telemetry {
    #[serde(default)]
    pub wall_clock_s: f64,
    #[serde(default)]
    pub spans: Vec<Span>,
    #[serde(default)]
    pub by_kind: Vec<KindTotal>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Span {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub depth: usize,
    #[serde(default)]
    pub offset_ms: f64,
    #[serde(default)]
    pub duration_ms: f64,
    #[serde(default)]
    pub attrs: Vec<(String, String)>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KindTotal {
    pub kind: String,
    pub count: usize,
    pub seconds: f64,
    pub share: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StateField {
    pub field: String,
    pub group: String,
    #[serde(rename = "where")]
    pub place: String,
}

/// One artefact selected in the argument rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Researcher,
    Skeptic,
    Visionary,
    Synthesizer,
    Arbiter,
    Final,
}

impl Step {
    pub const ALL: [Step; 5] = [
        Step::Researcher,
        Step::Skeptic,
        Step::Visionary,
        Step::Synthesizer,
        Step::Arbiter,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Step::Researcher => "researcher",
            Step::Skeptic => "skeptic",
            Step::Visionary => "visionary",
            Step::Synthesizer => "synthesizer",
            Step::Arbiter => "arbiter",
            Step::Final => "final",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Step::Researcher => "Researcher",
            Step::Skeptic => "Skeptic",
            Step::Visionary => "Visionary",
            Step::Synthesizer => "Synthesizer",
            Step::Arbiter => "Arbiter",
            Step::Final => "Final answer",
        }
    }

    /// Short label for narrow strips where the full name cannot fit.
    pub fn short(self) -> &'static str {
        match self {
            Step::Researcher => "Research",
            Step::Skeptic => "Skeptic",
            Step::Visionary => "Vision",
            Step::Synthesizer => "Merge",
            Step::Arbiter => "Score",
            Step::Final => "Final",
        }
    }

    pub fn role(self) -> &'static str {
        match self {
            Step::Researcher => "finds evidence",
            Step::Skeptic => "pushes back",
            Step::Visionary => "adds a fresh angle",
            Step::Synthesizer => "drafts the answer",
            Step::Arbiter => "scores and decides",
            Step::Final => "the final answer",
        }
    }

    pub fn from_id(id: &str) -> Option<Step> {
        Some(match id {
            "researcher" => Step::Researcher,
            "skeptic" => Step::Skeptic,
            "visionary" => Step::Visionary,
            "synthesizer" => Step::Synthesizer,
            "arbiter" => Step::Arbiter,
            "final" => Step::Final,
            _ => return None,
        })
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|s| *s == self)
            .unwrap_or(Self::ALL.len())
    }
}

impl Report {
    /// Replay one recorded scenario into a typed report.
    pub fn load(scenario: &str) -> Result<Self, String> {
        let value = crate::uireport::replay_named(scenario)?;
        Self::from_value(value)
    }

    pub fn from_value(value: Value) -> Result<Self, String> {
        serde_json::from_value(value).map_err(|error| format!("report shape: {error}"))
    }

    pub fn round(&self, number: u32) -> Option<&Round> {
        self.rounds.iter().find(|r| r.number == number)
    }

    pub fn last_round(&self) -> u32 {
        self.rounds.last().map(|r| r.number).unwrap_or(1)
    }

    pub fn converged(&self) -> bool {
        self.outcome.as_deref() == Some("converged")
    }

    pub fn tokens(&self) -> u64 {
        self.telemetry
            .spans
            .iter()
            .flat_map(|span| span.attrs.iter())
            .filter(|(key, _)| key == "in_tok" || key == "out_tok")
            .filter_map(|(_, value)| value.parse::<u64>().ok())
            .sum()
    }

    /// Claim lookup by id, with the round that produced it.
    pub fn claim(&self, id: &str) -> Option<(&Claim, u32)> {
        self.rounds.iter().find_map(|round| {
            round
                .artifacts
                .claims
                .iter()
                .find(|claim| claim.id == id)
                .map(|claim| (claim, round.number))
        })
    }

    pub fn challenge(&self, id: &str) -> Option<(&Challenge, u32)> {
        self.rounds.iter().find_map(|round| {
            round
                .artifacts
                .challenges
                .iter()
                .find(|challenge| challenge.id == id)
                .map(|challenge| (challenge, round.number))
        })
    }

    /// Total wall time of the run in milliseconds, floored so the timeline
    /// never divides by zero.
    pub fn wall_ms(&self) -> f64 {
        (self.telemetry.wall_clock_s * 1000.0).max(0.001)
    }
}
