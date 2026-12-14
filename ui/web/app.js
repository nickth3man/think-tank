// Think Tank dashboard — a plain-language view of one deliberation report.
// Every value shown comes from the report; nothing here is invented.

const STEPS = [
  {
    id: "researcher", name: "Researcher", role: "finds evidence", out: "Finding",
    what: "The Researcher is an AI agent. It searches the document library for evidence, then states what it found.",
  },
  {
    id: "skeptic", name: "Skeptic", role: "pushes back", out: "Challenge",
    what: "The Skeptic is an AI agent. It replies to the Researcher's finding: it disagrees, agrees, or partly agrees.",
  },
  {
    id: "visionary", name: "Visionary", role: "adds a fresh angle", out: "Idea",
    what: "The Visionary is an AI agent. It proposes an unusual idea that nobody has raised yet.",
  },
  {
    id: "synthesizer", name: "Synthesizer", role: "drafts the answer", out: "Draft",
    what: "The Synthesizer is an AI agent. It pulls the round into one draft answer and lists what is still unresolved.",
  },
  {
    id: "arbiter", name: "Arbiter", role: "scores & decides", out: "Score",
    what: "The Arbiter is not an AI model — it is a simple scoring rule. It measures how settled the answer is and decides whether to go another round or stop.",
  },
];
const STEP_BY_ID = Object.fromEntries(STEPS.map((s) => [s.id, s]));

const STANCE = { oppose: "Disagrees", support: "Agrees", refine: "Partly agrees" };
const STANCE_TIP = "How the Skeptic replied: disagrees, agrees, or partly agrees.";
const VERDICT = { continue: "Next round", converged: "Agreed", forced: "Stopped at limit" };
const SCENARIO_LABEL = {
  converge: "Agents agreed",
  forced: "Stopped at round limit",
};

const TIPS = {
  score: "The agreement score, from 0 to 1. It is high when the agents' position stops changing and few challenges disagree.",
  semantic: "How much this round's finding means the same thing as earlier rounds' findings. 1 = unchanged, 0 = completely different.",
  opposition: "The share of this round's challenges that disagree with the finding.",
  target: "The score the debate must reach before it can stop with agreement.",
  min: "The debate cannot stop on agreement before this many rounds have run.",
  max: "The debate always stops after this many rounds.",
  confidence: "How sure the agent says it is — its own statement, not a measured fact.",
  dimension: "An aspect of the question the agent rated its finding on, such as risk or impact.",
  tension: "A point of disagreement the Synthesizer did or did not settle.",
  directive: "The Arbiter's instruction for the agents in the next round.",
  span: "One timed step of the run.",
  replay: "A recorded example run played back through the real agent code. The AI answers are recordings, so this is a demonstration.",
  resolved: "The system never marks a challenge as resolved, so every one stays open.",
  sources: "Passages found in a small built-in document library, ranked by how closely they match the question.",
  llm: "Waiting for an AI model",
  node: "An agent's own step",
  vector_store: "Searching the document library",
  startup: "Preparing the run",
};
const TERM_KEYS = [
  "score", "target", "semantic", "opposition", "confidence", "dimension", "tension",
  "directive", "resolved", "sources", "replay",
];

const esc = (v) => String(v ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const n4 = (v) => Number(v).toFixed(4);
const n2 = (v) => Number(v).toFixed(2);
const tip = (key, text, plain = false) => `<span class="tip${plain ? " plain" : ""}" data-tip="${esc(TIPS[key] || key)}">${esc(text ?? key)}</span>`;
const clipText = (text, max = 52) => {
  const s = String(text ?? "").replace(/\s+/g, " ").trim();
  return s.length > max ? `${s.slice(0, max - 1).trimEnd()}…` : s;
};
const roundsWord = (n) => `${n} round${n === 1 ? "" : "s"}`;
const scenarioLabel = (name) => SCENARIO_LABEL[name] || name;

const app = document.getElementById("app");
let R = null; // report
let IX = null; // lookups
let sel = { round: 1, step: "final" };
let timer = null;
let tab = "timing";
let introOpen = true;
let techOpen = false;

// ---------- derived data ----------

function build(report) {
  const claims = new Map();
  const challenges = new Map();
  for (const r of report.rounds) {
    for (const c of r.artifacts.claims) claims.set(c.id, { ...c, n: r.number });
    for (const c of r.artifacts.challenges) challenges.set(c.id, { ...c, n: r.number });
  }
  // Spans are recorded as they finish; a round ends at its arbiter span.
  const spansByRound = new Map();
  let round = 1;
  for (const s of report.telemetry.spans) {
    const agent = s.name.split(".")[0] === "kb" ? "researcher" : s.name.split(".")[0];
    if (!spansByRound.has(round)) spansByRound.set(round, []);
    spansByRound.get(round).push({ ...s, agent });
    if (s.name.startsWith("arbiter")) round += 1;
  }
  return { claims, challenges, spansByRound };
}

const roundOf = (n) => R.rounds.find((r) => r.number === n);
const order = () => [...R.rounds.flatMap((r) => STEPS.map((s) => ({ round: r.number, step: s.id }))), { round: R.rounds.length, step: "final" }];
const verdictText = (kind) => VERDICT[kind] || kind;

// ---------- plain-language helpers ----------

function roundReason(r) {
  const t = n2(R.config.alignment_threshold);
  const score = n2(r.score);
  if (r.verdict.kind === "converged") {
    return `The score of ${score} reached the ${t} target after ${roundsWord(r.number)}, so the debate stopped.`;
  }
  if (r.verdict.kind === "forced") {
    return `Round ${r.number} hit the ${R.config.max_rounds}-round limit, so the debate stopped even though the score of ${score} was below the ${t} target.`;
  }
  return `The score of ${score} was below the ${t} target, so the debate went to another round.`;
}

function outcomeSentence() {
  const s = R.final.synthesis;
  const t = n2(R.config.alignment_threshold);
  const score = n2(s.alignment_score);
  if (R.outcome === "converged") {
    return `After ${roundsWord(s.rounds_taken)}, the score of ${score} reached the ${t} target — so the debate stopped and agreed on this answer.`;
  }
  return `The debate reached its ${R.config.max_rounds}-round limit before the score reached the ${t} target. This is the answer from the last round (score ${score}).`;
}

const reportUrl = (scenario) => `/api/report?scenario=${encodeURIComponent(scenario)}`;

function linkedStep() {
  const params = new URLSearchParams(location.hash.slice(1));
  const round = Number(params.get("r"));
  const step = params.get("s");
  if (!roundOf(round)) return null;
  if (step === "final") return { round: R.rounds.length, step };
  return STEPS.some((item) => item.id === step) ? { round, step } : null;
}

// ---------- small parts ----------

function chipAgent(id) {
  const s = STEP_BY_ID[id];
  return `<span class="chip agent a-${esc(id)}">${esc(s ? s.name : id)}</span>`;
}
const kv = (k, v) => `<div class="kv"><span class="k">${k}</span><span class="v">${v}</span></div>`;

function spark(values) {
  const max = Math.max(...values.map(Math.abs), 1e-9);
  return `<span class="spark" title="${values.length} numbers">${values.map((v) => `<i class="${v < 0 ? "neg" : ""}" style="height:${Math.max(2, Math.round((Math.abs(v) / max) * 22))}px"></i>`).join("")}</span>`;
}

function meter(value, max = 1) {
  const pct = Math.max(0, Math.min(100, (value / max) * 100));
  return `<span class="meter"><i style="width:${pct}%"></i></span>`;
}

function link(kind, id, label) {
  return `<button class="ref" data-ref="${kind}:${esc(id)}">${esc(label)}</button>`;
}

function claimLabel(id) {
  const c = IX.claims.get(id);
  return c ? `Round ${c.n} finding — “${clipText(c.content, 42)}”` : "earlier finding";
}

function challengeLabel(id) {
  const c = IX.challenges.get(id);
  return c ? `Round ${c.n} challenge (${STANCE[c.stance] || c.stance}) — “${clipText(c.content, 36)}”` : "earlier challenge";
}

function claimRef(id) {
  const c = IX.claims.get(id);
  return c
    ? `<div class="ref-card">${link("claim", id, claimLabel(id))}<span class="clip2 muted">${esc(c.content)}</span></div>`
    : `<span class="muted">${esc(id)}</span>`;
}

// ---------- header, intro, verdict ----------

function renderHeader(scenarios, current) {
  const options = scenarios.map((n) => `<option value="${esc(n)}" ${n === current ? "selected" : ""}>${esc(scenarioLabel(n))}</option>`).join("");
  return `<header class="top">
    <div class="brand">Think Tank</div>
    <span class="rule"></span>
    <div class="topic" title="${esc(R.topic)}">${esc(R.topic)}</div>
    <span class="replay" title="${esc(TIPS.replay)}">Replay · recorded example</span>
    <label class="scenario-label" for="scenario">Example:</label>
    <select id="scenario" aria-label="Choose a recorded example">${options}</select>
  </header>`;
}

function renderIntro() {
  return `<details class="panel intro" ${introOpen ? "open" : ""}>
    <summary><span class="intro-title">New here? Start with this</span><span class="summary-hint">show or hide</span></summary>
    <p class="lead">Four AI agents debate the question in rounds. After each round, a referee called the <b>Arbiter</b> scores how settled the answer is. When the score reaches the target, the debate stops and the result becomes <b>The answer</b>. This page replays a recorded example.</p>
    <div class="intro-grid">
      <div>
        <h2>How to read this page</h2>
        <ol class="howto">
          <li><b>The answer</b> is what the debate concluded and the score that ended it.</li>
          <li><b>Step through the debate</b> shows the five moves in every round. Press <b>Play</b>, or click any step, to read what that agent said.</li>
          <li><b>Why it stopped</b> explains the score in plain words, with a chart of how it changed round by round.</li>
        </ol>
      </div>
      <div>
        <h2>Who is involved</h2>
        <ul class="legend">
          ${STEPS.map((s) => `<li class="a-${s.id}"><i class="dot"></i><b>${esc(s.name)}</b> ${esc(s.role)}</li>`).join("")}
        </ul>
      </div>
    </div>
  </details>`;
}

function renderVerdict() {
  const s = R.final.synthesis;
  const ok = R.outcome === "converged";
  const pct = Math.max(0, Math.min(100, s.alignment_score * 100));
  return `<section class="hero" aria-label="The answer">
    <div class="hero-main">
      <div class="eyebrow">The answer</div>
      <h1>${esc(s.content)}</h1>
      <div class="outcome">
        <span class="seal ${ok ? "ok" : "stop"}">${ok ? "Agreed" : "Stopped at round limit"}</span>
        <span class="facts"><b>${s.rounds_taken}</b> of <b>${R.config.max_rounds}</b> rounds · score <b>${n2(s.alignment_score)}</b> · target <b>${n2(R.config.alignment_threshold)}</b></span>
      </div>
      <p class="plain-why">${esc(outcomeSentence())}</p>
    </div>
    <div class="dial ${ok ? "" : "stop"}" style="--p:${pct};--t:${R.config.alignment_threshold}" role="img" aria-label="Agreement score ${n2(s.alignment_score)} out of 1, against a target of ${n2(R.config.alignment_threshold)}">
      <div class="ring"></div><div class="glow"></div><i class="mark" title="The brass tick marks the ${n2(R.config.alignment_threshold)} target"></i>
      <div class="value">${n2(s.alignment_score)}<small>score</small></div>
      <div class="target">target ${n2(R.config.alignment_threshold)} <span class="target-mark">▴</span></div>
    </div>
  </section>`;
}

// ---------- process graph ----------

function preview(round, stepId) {
  const a = round.artifacts;
  switch (stepId) {
    case "researcher": return a.claims[0]?.content ?? "";
    case "skeptic": return a.challenges[0] ? `${STANCE[a.challenges[0].stance] || a.challenges[0].stance}: ${a.challenges[0].content}` : "";
    case "visionary": return a.lateral_ideas[0]?.content ?? "";
    case "synthesizer": return a.synthesis_attempts[0]?.content ?? "";
    default: return `score ${n2(round.score)} · ${verdictText(round.verdict.kind)}`;
  }
}

function renderRail() {
  const rounds = R.rounds.map((r) => `<div class="rail-round">
      <div class="rail-head"><span>Round ${r.number}</span><span class="chip ${r.verdict.kind === "continue" ? "warn" : r.verdict.kind === "converged" ? "good" : "bad"}">${esc(verdictText(r.verdict.kind))}</span><b>${n2(r.score)}</b></div>
      ${STEPS.map((s) => `<button class="rail-step ${sel.round === r.number && sel.step === s.id ? "on" : ""} a-${s.id}" data-go="${r.number}:${s.id}" aria-current="${sel.round === r.number && sel.step === s.id ? "true" : "false"}" title="${esc(s.what)}">
        <i class="dot"></i><span class="who">${esc(s.name)}</span><span class="clip">${esc(preview(r, s.id))}</span></button>`).join("")}
    </div>`).join("");
  return `<nav class="rail" aria-label="Debate steps"><div class="rail-title">The debate, round by round</div>${rounds}
    <button class="rail-step final ${sel.step === "final" ? "on" : ""}" data-go="${R.rounds.length}:final" aria-current="${sel.step === "final" ? "true" : "false"}"><i class="dot"></i><span class="who">Final answer</span><span class="clip">${esc(R.final.synthesis.content)}</span></button></nav>`;
}

function renderGraph() {
  const pos = { researcher: 74, skeptic: 230, visionary: 386, synthesizer: 542, arbiter: 698 };
  const y = 74, w = 128, h = 66;
  const r = roundOf(sel.round);
  const counts = {
    researcher: r.artifacts.claims.length,
    skeptic: r.artifacts.challenges.length,
    visionary: r.artifacts.lateral_ideas.length,
    synthesizer: r.artifacts.synthesis_attempts.length,
    arbiter: n2(r.score),
  };
  const unit = { researcher: "finding", skeptic: "challenge", visionary: "idea", synthesizer: "draft" };
  const countText = (id) => {
    if (id === "arbiter") return `score ${counts[id]}`;
    const n = counts[id];
    return `${n} ${unit[id]}${n === 1 ? "" : "s"}`;
  };
  const idx = STEPS.findIndex((s) => s.id === sel.step);
  const status = (i) => (sel.step === "final" ? "done" : i < idx ? "done" : i === idx ? "active" : "idle");
  const nodes = STEPS.map((s, i) => `<g class="node a-${s.id} ${status(i)}" data-go="${sel.round}:${s.id}" tabindex="0" role="button" aria-label="${esc(s.name)}: ${esc(s.role)}. ${esc(countText(s.id))}">
      <rect x="${pos[s.id] - w / 2}" y="${y - h / 2}" width="${w}" height="${h}" rx="10"/>
      <text x="${pos[s.id]}" y="${y - 10}" class="nm">${esc(s.name)}</text>
      <text x="${pos[s.id]}" y="${y + 6}" class="rl">${esc(s.role)}</text>
      <text x="${pos[s.id]}" y="${y + 21}" class="ct">${esc(countText(s.id))}</text></g>`).join("");
  const arrows = STEPS.slice(0, -1).map((s, i) => {
    const x1 = pos[s.id] + w / 2, x2 = pos[STEPS[i + 1].id] - w / 2;
    return `<path class="edge ${i < idx || sel.step === "final" ? "lit" : ""}" d="M${x1} ${y} H${x2 - 6}" marker-end="url(#ah)"/>`;
  }).join("");
  const again = r.verdict.kind === "continue";
  const t = R.config.alignment_threshold;
  const why = again ? `score ${n2(r.score)} is below ${n2(t)}` : r.verdict.kind === "converged" ? "the answer was settled" : "round limit reached";
  const loop = `<path class="edge loop ${again ? "lit" : ""}" d="M${pos.arbiter} ${y + h / 2} V${y + 82} H${pos.researcher} V${y + h / 2 + 6}" marker-end="url(#ah)"/>
    <text x="${(pos.arbiter + pos.researcher) / 2}" y="${y + 78}" class="lp">${again ? `GO AGAIN — ${esc(why)}` : r.verdict.kind === "forced" ? "GO AGAIN — blocked by the round limit" : "GO AGAIN — not needed"}</text>`;
  const exit = `<path class="edge exit ${!again ? "lit" : ""}" d="M${pos.arbiter + w / 2} ${y} H878" marker-end="url(#ah)"/>
    <text x="${pos.arbiter + w / 2 + 6}" y="${y - 10}" class="ex ${!again ? "lit" : ""}">${again ? "STOP — not yet" : `STOP — ${esc(why)}`}</text>`;
  return `<svg class="graph" viewBox="0 0 1050 200" role="img" aria-label="Round ${sel.round}: the five steps in order, with the Arbiter either looping back or stopping">
    <defs><marker id="ah" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0 L10 5 L0 10z" fill="currentColor"/></marker></defs>
    ${arrows}${loop}${exit}${nodes}</svg>`;
}

function renderControls() {
  const pills = R.rounds.map((r) => `<button class="pill ${sel.round === r.number ? "on" : ""}" data-go="${r.number}:${sel.step === "final" ? "arbiter" : sel.step}" aria-label="Show round ${r.number}">Round ${r.number}</button>`).join("");
  const showing = sel.step === "final" ? "Final answer" : `${STEP_BY_ID[sel.step]?.name || sel.step}`;
  return `<div class="controls">
    <button class="btn" data-act="prev" aria-label="Previous step">← Previous</button>
    <button class="btn play" data-act="play" aria-label="${timer ? "Pause" : "Play the debate"}" title="Space also plays">${timer ? "❚❚ Pause" : "▶ Play"}</button>
    <button class="btn" data-act="next" aria-label="Next step">Next →</button>
    <span class="round-pick" role="group" aria-label="Choose a round"><span class="round-pick-label">Round:</span>${pills}</span>
    <span class="viewing">Now reading: <b>${sel.step === "final" ? showing : `Round ${sel.round} · ${showing}`}</b></span>
    <span class="controls-hint">Click any step below · ← → move · Space plays</span>
  </div>`;
}

function countTextFor(id, r) {
  const unit = { researcher: "finding", skeptic: "challenge", visionary: "idea", synthesizer: "draft" };
  if (id === "arbiter") return `score ${n2(r.score)}`;
  const n = {
    researcher: r.artifacts.claims.length,
    skeptic: r.artifacts.challenges.length,
    visionary: r.artifacts.lateral_ideas.length,
    synthesizer: r.artifacts.synthesis_attempts.length,
  }[id];
  return `${n} ${unit[id]}${n === 1 ? "" : "s"}`;
}

function renderStepList() {
  const r = roundOf(sel.round);
  return `<div class="step-list" role="group" aria-label="Steps in round ${sel.round}">${STEPS.map((s) => `<button class="step-btn a-${s.id} ${sel.step === s.id ? "on" : ""}" data-go="${sel.round}:${s.id}">
    <i class="dot"></i><span class="step-main"><b>${esc(s.name)}</b> <span class="muted">${esc(s.role)}</span></span><span class="step-count">${esc(countTextFor(s.id, r))}</span></button>`).join("")}</div>`;
}

function renderProcess() {
  return `<div class="panel flow">
    <h2>Step through the debate <span class="muted">— each round has the same five steps. The Arbiter scores the round, then the debate either goes again or stops.</span></h2>
    ${renderControls()}
    <div class="graph-wrap">${renderGraph()}</div>
    ${renderStepList()}
  </div>`;
}

// ---------- detail ----------

function spanFooter(agent) {
  const spans = (IX.spansByRound.get(sel.round) || []).filter((s) => s.agent === agent);
  if (!spans.length) return "";
  return `<div class="spans">${spans.map((s) => {
    const at = Object.fromEntries(s.attrs);
    const extra = [at.model, at.in_tok != null ? `${at.in_tok}→${at.out_tok} tok` : null].filter(Boolean).join(" · ");
    const label = { llm: "model call", node: "agent step", vector_store: "doc search", startup: "setup", arbiter: "score step" }[s.kind] || s.kind;
    return `<span class="chip kind-${esc(s.kind)}" title="${esc(s.name)} — ${esc(TIPS[s.kind] || s.kind)}">${esc(label)} · measured ${n2(s.duration_ms)} ms${extra ? ` · ${esc(extra)}` : ""}</span>`;
  }).join("")}</div>`;
}

function confChip(level) {
  return `<span class="chip ${{ high: "good", medium: "warn", low: "bad" }[level] || ""}" title="${esc(TIPS.confidence)}">Confidence: ${esc(level)}</span>`;
}

function detailClaim(c) {
  return `<article class="card a-researcher" id="claim-${esc(c.id)}">
    <div class="row">${chipAgent(c.agent_id)}<span class="kind-label">Finding</span>${confChip(c.confidence)}</div>
    <p class="text">${esc(c.content)}</p>
    ${kv("Evidence", esc(c.evidence_summary))}
    ${kv("Rated on", Object.entries(c.dimensions).map(([k, v]) => `<span class="chip" title="${esc(TIPS.dimension)}">${esc(k)}: <b>${esc(v)}</b></span>`).join("") || "—")}
    ${kv("Meaning code", `<details class="inline-more"><summary>${spark(c.embedding)} <span class="muted">${c.embedding.length} numbers the Arbiter uses to compare meaning</span></summary><span class="muted">The finding's text turned into a list of numbers. Findings with similar meaning have similar numbers.</span></details>`)}
  </article>`;
}

function detailChallenge(c) {
  const cls = { oppose: "bad", support: "good", refine: "warn" }[c.stance] || "";
  return `<article class="card a-skeptic" id="challenge-${esc(c.id)}">
    <div class="row">${chipAgent(c.agent_id)}<span class="kind-label">Challenge</span><span class="chip ${cls} big" title="${esc(STANCE_TIP)}">${esc(STANCE[c.stance] || c.stance)}</span>
      <span class="chip warn" title="${esc(TIPS.resolved)}">Still open</span></div>
    <p class="text">${esc(c.content)}</p>
    ${kv("Why", esc(c.reasoning))}
    ${kv("About", claimRef(c.target_claim_id))}
  </article>`;
}

function detailIdea(e) {
  return `<article class="card a-visionary"><div class="row">${chipAgent(e.agent_id)}<span class="kind-label">Fresh idea</span></div>
    <p class="text">${esc(e.content)}</p>
    ${kv("Why it's new", esc(e.novelty_rationale))}
    ${kv("Builds on", e.related_claim_ids.map(claimRef).join("") || "—")}</article>`;
}

function listItems(items, cls) {
  return items.length ? `<ul class="tl ${cls}">${items.map((i) => `<li>${esc(i)}</li>`).join("")}</ul>` : "—";
}

function detailMerge(s) {
  return `<article class="card a-synthesizer"><div class="row">${chipAgent(s.agent_id)}<span class="kind-label">Draft answer</span>${confChip(s.confidence)}</div>
    <p class="text">${esc(s.content)}</p>
    ${kv(tip("tension", "Settled", true), listItems(s.resolved_tensions, "ok"))}
    ${kv(tip("tension", "Still unresolved", true), listItems(s.remaining_tensions, "open"))}
    ${kv("Based on", s.incorporated_claim_ids.map(claimRef).join("") || "—")}</article>`;
}

function detailArbiter(r) {
  const p = r.score_parts;
  const comps = p.comparisons.length
    ? p.comparisons.map((c) => `<div class="compare">${link("claim", c.a, claimLabel(c.a))}<span class="compare-vs">compared with</span>${link("claim", c.b, claimLabel(c.b))}<span class="muted"> — ${Math.round(c.cosine * 100)}% similar in meaning${c.scope === "same_round" ? " (same round)" : ""}</span></div>`).join("")
    : `<span class="muted">There was no earlier round to compare with yet, so this part of the score is 0.</span>`;
  const d = r.directive;
  const next = r.verdict.kind === "continue" && d
    ? `<details class="more"><summary>What the Arbiter told the agents for the next round</summary>
        ${kv("Instruction", `<span class="quote">${esc(d.prompt)}</span>`)}
        ${kv("Focus", d.focus_dimensions.map((f) => `<span class="chip">${esc(f)}</span>`).join("") || "—")}
        ${kv("Disagreements to resolve", `<span class="quote pre">${esc(d.disagreement_summary)}</span>`)}
      </details>`
    : "";
  return `<article class="card a-arbiter"><div class="row">${chipAgent("arbiter")}<span class="kind-label">Decision</span><span class="chip ${r.verdict.kind === "continue" ? "warn" : r.verdict.kind === "converged" ? "good" : "bad"} big">${esc(verdictText(r.verdict.kind))}</span></div>
    <p class="text">${esc(roundReason(r))}</p>
    ${kv(tip("semantic", "Did the position change?", true), comps)}
    ${next}
  </article>`;
}

function detailFinal() {
  const s = R.final.synthesis;
  const ok = R.outcome === "converged";
  return `<article class="card final ${ok ? "" : "forced"}"><div class="row"><span class="chip ${ok ? "good" : "bad"} big">${ok ? "Agreed" : "Stopped at round limit"}</span><span class="kind-label">Final answer</span></div>
    <p class="text">${esc(s.content)}</p>
    ${kv("Rounds", esc(s.rounds_taken))}${kv("Score", n2(s.alignment_score))}
    ${kv("Based on", s.contributing_claim_ids.map(claimRef).join("") || "—")}
    ${kv(`Still unresolved (${s.unresolved_challenges.length})`, s.unresolved_challenges.map((id) => { const c = IX.challenges.get(id); return c ? `<div class="ref-card">${link("challenge", id, challengeLabel(id))}<span class="clip2 muted">${esc(c.content)}</span></div>` : `<span class="muted">${esc(id)}</span>`; }).join("") || "—")}
  </article>`;
}

function renderDetail() {
  const r = roundOf(sel.round);
  const a = r.artifacts;
  let body;
  switch (sel.step) {
    case "researcher": body = a.claims.map(detailClaim).join(""); break;
    case "skeptic": body = a.challenges.map(detailChallenge).join(""); break;
    case "visionary": body = a.lateral_ideas.map(detailIdea).join(""); break;
    case "synthesizer": body = a.synthesis_attempts.map(detailMerge).join(""); break;
    case "arbiter": body = detailArbiter(r); break;
    default: body = detailFinal();
  }
  const s = STEP_BY_ID[sel.step];
  const title = s ? `Round ${esc(sel.round)} · ${esc(s.name)}` : "Final answer";
  const kicker = s ? `What this step produced` : "What the debate settled on";
  const what = s ? `<p class="step-what">${esc(s.what)}</p>` : `<p class="step-what">The answer the debate stopped with, and the findings and challenges behind it.</p>`;
  return `<div class="panel detail"><h2>${title} <small class="kicker">${esc(kicker)}</small></h2>${what}${body}</div>`;
}

// ---------- why it stopped + chart ----------

function renderChart() {
  const t = R.config.alignment_threshold;
  const bars = R.rounds.map((r, i) => {
    const bw = 66, gap = 44, x = 40 + i * (bw + gap), hgt = r.score * 100;
    return `<g class="bar ${sel.round === r.number ? "on" : ""}" data-go="${r.number}:arbiter" tabindex="0" role="button" aria-label="Round ${r.number}, score ${n2(r.score)}">
      <rect x="${x}" y="${120 - hgt}" width="${bw}" height="${Math.max(hgt, 1)}" rx="3"/>
      <text x="${x + bw / 2}" y="${112 - hgt}" class="bv">${n2(r.score)}</text>
      <text x="${x + bw / 2}" y="138" class="bl">Round ${r.number}</text></g>`;
  }).join("");
  const width = 70 + R.rounds.length * 110;
  const targetY = 120 - t * 100;
  const chart = `<svg class="chart" viewBox="0 0 ${width} 156" role="img" aria-label="Score by round against the target of ${n2(t)}">
    <line x1="30" x2="${width - 6}" y1="${targetY}" y2="${targetY}" class="tl"/>
    <text x="34" y="${Math.max(12, targetY - 6)}" class="tt">target ${n2(t)}</text>
    <line x1="30" x2="30" y1="14" y2="120" class="ax"/><line x1="30" x2="${width - 6}" y1="120" y2="120" class="ax"/>
    <text x="26" y="24" class="ay" text-anchor="end">1</text><text x="26" y="123" class="ay" text-anchor="end">0</text>${bars}</svg>`;
  return chart;
}

function renderWhy() {
  const r = roundOf(sel.round);
  const t = R.config.alignment_threshold;
  const scoreOk = r.score + 1e-9 >= t;
  const minOk = r.number >= R.config.min_rounds;
  const hitMax = r.number >= R.config.max_rounds;
  const stopped = r.verdict.kind !== "continue";
  const checks = [
    {
      state: scoreOk ? "yes" : "wait",
      icon: scoreOk ? "✓" : "•",
      text: scoreOk ? `The score ${n2(r.score)} is at or above the ${n2(t)} target.` : `The score ${n2(r.score)} is below the ${n2(t)} target — not settled enough to stop yet.`,
    },
    {
      state: minOk ? "yes" : "wait",
      icon: minOk ? "✓" : "•",
      text: minOk ? `${roundsWord(r.number)} ran; at least ${R.config.min_rounds} are needed before stopping.` : `Only ${roundsWord(r.number)} ran; at least ${R.config.min_rounds} are needed before stopping.`,
    },
    {
      state: hitMax ? "limit" : "yes",
      icon: hitMax ? "■" : "✓",
      text: hitMax ? `The ${R.config.max_rounds}-round limit was reached, so the debate had to stop.` : `Stopped before the ${R.config.max_rounds}-round limit (round ${r.number} of ${R.config.max_rounds}).`,
    },
  ].map((c) => `<li class="check ${c.state}"><b aria-hidden="true">${c.icon}</b><span>${c.text}</span></li>`).join("");
  const p = r.score_parts;
  const opposed = r.artifacts.challenges.filter((c) => c.stance === "oppose").length;
  const sem = p.semantic_term, opp = p.opposition_term;
  return `<div class="panel why">
    <h2>${stopped ? `Why the debate stopped after round ${r.number}` : `Why the debate went to another round`}<span class="muted"> — what the Arbiter checked</span></h2>
    <p class="verdict-sentence ${r.verdict.kind}">${esc(roundReason(r))}</p>
    <ul class="checks">${checks}</ul>
    <p class="helper">The score runs from 0 to 1. Most of it (80%) measures whether the agents' position stops moving from round to round; the rest (20%) rewards rounds where few challenges disagree.</p>
    ${renderChart()}
    <details class="more"><summary>Show the score calculation</summary>
      <div class="stack" title="semantic part + opposition part"><i class="s" style="width:${sem * 100}%"></i><i class="o" style="width:${opp * 100}%"></i></div>
      <table class="calc"><tbody>
        <tr><td><i class="sw s"></i>${tip("semantic", "Position stayed steady", true)} <small>how alike this round's finding is to earlier findings (${n4(p.semantic_alignment)})</small></td><td class="n">× 0.80</td><td class="n">= ${n4(sem)}</td></tr>
        <tr><td><i class="sw o"></i>${tip("opposition", "Challenges rarely disagreed", true)} <small>share that did not disagree: ${opposed} of ${p.challenge_count} disagreed (${n4(p.opposition_ratio)})</small></td><td class="n">× 0.20</td><td class="n">= ${n4(opp)}</td></tr>
        <tr class="sum"><td>Score for round ${r.number}</td><td></td><td class="n">${n4(r.score)}</td></tr>
      </tbody></table>
      <p class="helper">${p.comparisons.length ? `${p.comparisons.length} finding pair${p.comparisons.length === 1 ? "" : "s"} × 0.80 = the semantic part.` : "Round 1 has no earlier round to compare with, so its semantic part is 0."} Challenges marked resolved are recorded in the data but not used in the score.</p>
    </details>
  </div>`;
}

// ---------- sources ----------

function renderEvidence() {
  const e = R.evidence;
  return `<div class="panel sources">
    <h2>Sources the Researcher used <span class="muted">— the closest matches from the document library</span></h2>
    <p class="helper">Each passage is shown with a score for how closely its meaning matches the question: 1.00 would be a perfect match, 0.00 unrelated, and below 0 means opposite.</p>
    <div class="ev">${e.documents.map((d, i) => `<div class="ev-row"><span class="n">#${i + 1}</span><span>${esc(d.text)}</span>
      <span class="sim" title="${esc(TIPS.sources)}">${meter(Math.max(d.similarity, 0))}<b>${n2(d.similarity)}</b></span></div>`).join("")}</div>
  </div>`;
}

// ---------- technical details ----------

const SPAN_LABEL = {
  "kb.retrieve": "search the document library",
  "researcher.llm": "researcher asks the model for a finding",
  "skeptic.llm": "skeptic asks the model for a reply",
  "visionary.llm": "visionary asks the model for an idea",
  "synthesizer.llm": "synthesizer asks the model for a draft",
  "arbiter.score": "arbiter scores the round",
  "researcher": "researcher step, whole", "skeptic": "skeptic step, whole",
  "visionary": "visionary step, whole", "synthesizer": "synthesizer step, whole",
};
const spanLabel = (n) => SPAN_LABEL[n] || n;

function renderTiming() {
  const t = R.telemetry;
  const wall = Math.max(t.wall_clock_s * 1000, 0.001);
  const KIND_LABEL = { llm: "waiting on the model", node: "agent's own step", vector_store: "document search", startup: "setup", arbiter: "scoring" };
  const kinds = t.by_kind.map((k) => `<span class="chip kind-${esc(k.kind)}" title="${esc(TIPS[k.kind] || "")}">${esc(KIND_LABEL[k.kind] || k.kind)} · ${k.count}× · ${n2(k.seconds * 1000)} ms · ${n2(k.share)}% of run</span>`).join("");
  const head = `<div class="wf-head"><span>what ran</span><span>when, across the whole run</span><span>how long</span></div>`;
  const rows = t.spans.map((s) => {
    const agent = s.name.split(".")[0] === "kb" ? "researcher" : s.name.split(".")[0];
    const attrs = s.attrs.map(([k, v]) => `${k}=${v}`).join(" ");
    return `<div class="wf-row a-${agent} ${sel.step === agent ? "hl" : ""}" title="${esc(attrs)}">
      <span class="wf-name" style="padding-left:${s.depth * 12}px" title="${esc(s.name)}">${esc(spanLabel(s.name))}</span>
      <span class="wf-track"><i class="kind-${esc(s.kind)}" style="left:${((s.offset_ms / wall) * 100).toFixed(2)}%;width:${Math.max((s.duration_ms / wall) * 100, 0.4).toFixed(2)}%"></i></span>
      <span class="n">${n2(s.duration_ms)} ms</span></div>`;
  }).join("");
  return `<div class="kinds">${kinds}</div>${head}<div class="wf">${rows}</div>`;
}

function renderSettings() {
  const c = R.config;
  const tokens = R.telemetry.spans.reduce((a, sp) => a + sp.attrs.reduce((b, [k, v]) => b + (k === "in_tok" || k === "out_tok" ? Number(v) || 0 : 0), 0), 0);
  const chips = [
    ["Score target", n2(c.alignment_threshold)],
    ["Minimum rounds", c.min_rounds],
    ["Maximum rounds", c.max_rounds],
    ["Chat model", `${R.providers.chat?.name} · ${R.providers.chat?.default_model}`],
    ["Embedding model", `${R.providers.embedding?.name} · ${R.providers.embedding?.model}`],
    ["Findings", R.final.claims_total],
    ["Challenges", R.final.challenges_total],
    ["Ideas", R.final.lateral_ideas_total],
    ["Drafts", R.final.synthesis_attempts_total],
    ["Time", `${n2(R.telemetry.wall_clock_s * 1000)} ms`],
    ["Tokens", tokens],
    ["Example", R.source.scenario],
    ["Run id", R.run_id],
    ["Built", new Date(R.generated_at).toLocaleTimeString(undefined, { hour12: false })],
    ["Schema", `v${R.schema_version}`],
    ...Object.entries(c.values).map(([k, v]) => [`set ${k}`, v]),
  ];
  const scenario = chrome.current;
  return `<div class="chips">${chips.map(([k, v]) => `<span class="chip"><span class="muted">${esc(k)}</span> <b>${esc(v)}</b></span>`).join("")}
    <a class="ref" href="${reportUrl(scenario)}" download="think-tank-${esc(scenario)}.json">Download replay JSON</a></div>`;
}

function renderFields() {
  const groups = {};
  for (const f of R.state_fields) (groups[f.group] ||= []).push(f);
  return `<div class="fields">${Object.entries(groups).map(([g, fs]) => `<div class="fgroup"><b>${esc(g)}</b>${fs.map((f) => `<span class="chip" title="${esc(f.where)}">${esc(f.field.split(".").pop())}</span>`).join("")}</div>`).join("")}</div>`;
}

function renderTerms() {
  return `<dl class="terms">${TERM_KEYS.map((k) => `<dt>${esc(k === "semantic" ? "position stayed steady" : k === "opposition" ? "challenges disagreed" : k)}</dt><dd>${esc(TIPS[k])}</dd>`).join("")}</dl>`;
}

const TABS = {
  timing: ["Timing", renderTiming],
  settings: ["Run settings", renderSettings],
  fields: ["Data fields", renderFields],
  terms: ["Glossary", renderTerms],
};

function renderTech() {
  return `<details class="panel tech" ${techOpen ? "open" : ""}>
    <summary><span class="tech-title">Technical details</span><span class="muted"> — timings, run settings, data fields and a glossary</span></summary>
    <div class="tabs" role="tablist" aria-label="Technical details">${Object.entries(TABS).map(([id, [label]]) => `<button role="tab" id="tab-${id}" aria-controls="tabpanel" aria-selected="${tab === id}" tabindex="${tab === id ? 0 : -1}" class="${tab === id ? "on" : ""}" data-tab="${id}">${esc(label)}</button>`).join("")}</div>
    <div class="tabbody" role="tabpanel" id="tabpanel" aria-labelledby="tab-${tab}">${TABS[tab][1]()}</div>
  </details>`;
}

// ---------- frame ----------

let chrome = { scenarios: [], current: "" };

function render() {
  const scrollRail = document.querySelector(".rail")?.scrollTop ?? 0;
  const active = document.activeElement;
  const focusKey = active?.dataset?.go ? "go" : active?.dataset?.act ? "act" : active?.dataset?.tab ? "tab" : null;
  const focusVal = focusKey ? active.dataset[focusKey] : null;
  app.innerHTML = `${renderHeader(chrome.scenarios, chrome.current)}
    ${renderIntro()}
    ${renderVerdict()}
    ${renderProcess()}
    <main class="grid" id="main" tabindex="-1">
      ${renderRail()}
      <div class="center">
        ${renderDetail()}
        ${renderWhy()}
        ${renderEvidence()}
      </div>
    </main>
    ${renderTech()}`;
  const rail = document.querySelector(".rail");
  if (rail) {
    rail.scrollTop = scrollRail;
    const on = rail.querySelector(".on");
    if (on && rail.scrollHeight > rail.clientHeight) {
      const rr = rail.getBoundingClientRect(), or = on.getBoundingClientRect();
      if (or.top < rr.top) rail.scrollTop += or.top - rr.top - 8;
      else if (or.bottom > rr.bottom) rail.scrollTop += or.bottom - rr.bottom + 8;
    }
  }
  if (focusKey) document.querySelector(`[data-${focusKey}="${focusVal}"]`)?.focus({ preventScroll: true });
  app.querySelector("details.intro")?.addEventListener("toggle", (event) => { introOpen = event.currentTarget.open; });
  app.querySelector("details.tech")?.addEventListener("toggle", (event) => { techOpen = event.currentTarget.open; });
  const url = new URL(location.href);
  url.searchParams.set("scenario", chrome.current);
  url.hash = `r=${sel.round}&s=${sel.step}`;
  history.replaceState(null, "", url);
}

function go(round, step) {
  sel = { round: Number(round), step };
  render();
}

function stepBy(delta) {
  const seq = order();
  const i = seq.findIndex((s) => s.round === sel.round && s.step === sel.step);
  const next = seq[Math.min(Math.max(i + delta, 0), seq.length - 1)];
  go(next.round, next.step);
  return next;
}

const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

function play() {
  if (timer) { clearTimeout(timer); timer = null; render(); return; }
  go(1, "researcher");
  const tick = () => {
    const seq = order();
    const i = seq.findIndex((s) => s.round === sel.round && s.step === sel.step);
    if (i >= seq.length - 1) { timer = null; render(); return; }
    stepBy(1);
    timer = setTimeout(tick, reducedMotion() ? 600 : 1150);
  };
  timer = setTimeout(tick, reducedMotion() ? 600 : 1150);
  render();
}

document.querySelector(".skip").addEventListener("click", (event) => {
  const main = document.getElementById("main");
  if (!main) return;
  event.preventDefault();
  main.focus();
  main.scrollIntoView();
});

app.addEventListener("click", (event) => {
  const t = event.target.closest("[data-go],[data-act],[data-tab],[data-ref]");
  if (!t) return;
  if (t.dataset.go) {
    const [r, s] = t.dataset.go.split(":");
    go(r, s);
  } else if (t.dataset.tab) {
    tab = t.dataset.tab;
    render();
  } else if (t.dataset.act === "play") play();
  else if (t.dataset.act === "next") stepBy(1);
  else if (t.dataset.act === "prev") stepBy(-1);
  else if (t.dataset.ref) {
    const [kind, id] = t.dataset.ref.split(":");
    const item = (kind === "claim" ? IX.claims : IX.challenges).get(id);
    if (item) {
      go(item.n, kind === "claim" ? "researcher" : "skeptic");
      document.getElementById(`${kind}-${id}`)?.classList.add("flash");
    }
  }
});
function focusTab(index) {
  const tabs = [...document.querySelectorAll('[role="tab"]')];
  const next = tabs[(index + tabs.length) % tabs.length];
  if (!next) return;
  tab = next.dataset.tab;
  render();
  document.querySelector(`[role="tab"][data-tab="${tab}"]`)?.focus();
}

app.addEventListener("keydown", (event) => {
  const target = event.target;
  if ((event.key === "Enter" || event.key === " ") && target.matches?.("[data-go]")) {
    event.preventDefault();
    target.click();
    return;
  }
  const tabEl = target.closest?.('[role="tab"]');
  if (tabEl) {
    const tabs = [...document.querySelectorAll('[role="tab"]')];
    const i = tabs.indexOf(tabEl);
    if (event.key === "ArrowRight") { event.preventDefault(); focusTab(i + 1); }
    else if (event.key === "ArrowLeft") { event.preventDefault(); focusTab(i - 1); }
    else if (event.key === "Home") { event.preventDefault(); focusTab(0); }
    else if (event.key === "End") { event.preventDefault(); focusTab(tabs.length - 1); }
    return;
  }
  if (target.closest?.("input, select, textarea, summary")) return;
  if (event.key === " " && target.closest?.("button")) return;
  const typing = ["INPUT", "SELECT", "TEXTAREA"].includes(document.activeElement?.tagName);
  if (typing) return;
  const stepKeys = { 1: "researcher", 2: "skeptic", 3: "visionary", 4: "synthesizer", 5: "arbiter", 0: "final" };
  if (event.key === "ArrowRight") { event.preventDefault(); stepBy(1); }
  else if (event.key === "ArrowLeft") { event.preventDefault(); stepBy(-1); }
  else if (event.key === "Home") { event.preventDefault(); const s = order()[0]; go(s.round, s.step); }
  else if (event.key === "End") { event.preventDefault(); const s = order().at(-1); go(s.round, s.step); }
  else if (event.key === " ") { event.preventDefault(); play(); }
  else if (event.key in stepKeys) { event.preventDefault(); go(sel.round, stepKeys[event.key]); }
});
app.addEventListener("change", (event) => {
  if (event.target.id === "scenario") {
    const u = new URL(location.href);
    u.hash = "";
    u.searchParams.set("scenario", event.target.value);
    location.href = u;
  }
});

async function getJson(url) {
  const response = await fetch(url);
  const body = await response.json();
  if (!response.ok) throw new Error(body.error || `${url}: ${response.status}`);
  return body;
}

async function load() {
  const { scenarios } = await getJson("/api/scenarios");
  const asked = new URL(location.href).searchParams.get("scenario");
  const current = scenarios.includes(asked) ? asked : scenarios[0];
  R = await getJson(reportUrl(current));
  IX = build(R);
  chrome = { scenarios, current };
  sel = linkedStep() ?? order().at(-1);
  document.title = `Think Tank · ${R.topic}`;
  render();
}

load().catch((error) => {
  app.innerHTML = `<div class="error" role="alert"><b>Could not load</b> ${esc(error.message)}</div>`;
});

// Deep links: a hash change selects another round/step without a reload.
window.addEventListener("hashchange", () => {
  if (!R || location.hash === "#main") return;
  const target = linkedStep() ?? order().at(-1);
  go(target.round, target.step);
});

// Dev live-reload: reload when any file under ui/web changes.
let seenVersion = null;
let checkingVersion = false;

async function checkVersion() {
  if (document.hidden || checkingVersion) return;
  checkingVersion = true;
  try {
    const response = await fetch("/__version");
    if (!response.ok) return;
    const version = await response.text();
    if (seenVersion !== null && version !== seenVersion) location.reload();
    seenVersion = version;
  } catch { /* server restarting */ }
  finally {
    checkingVersion = false;
  }
}

document.addEventListener("visibilitychange", checkVersion);
setInterval(checkVersion, 700);
