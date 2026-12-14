// Headless regression capture for the web dashboard.
//
// Starts the real UI server on a private port, drives it with headless Chromium
// at five window classes, and fails on the defects this redesign was meant to
// remove: horizontal overflow, an unstyled focus ring, a missing hero, and a
// non-roving tablist. Screenshots are written for human inspection.
//
// Run: NODE_PATH=<dir with playwright-core> node ui/web/tests/capture.cjs <out-dir>

const { chromium } = require("playwright-core");
const { spawn } = require("child_process");
const fs = require("fs");
const path = require("path");

const OUT = process.argv[2] || "target/tmp/web-shots/latest";
const PORT = Number(process.env.THINK_TANK_UI_TEST_PORT || 5199);
const BASE = `http://127.0.0.1:${PORT}/`;
const BIN = process.env.THINK_TANK_UI_BIN || path.join("rust", "target", "release", "think-tank-ui");
function findChromium() {
  if (process.env.CHROME_HEADLESS_SHELL && fs.existsSync(process.env.CHROME_HEADLESS_SHELL)) {
    return process.env.CHROME_HEADLESS_SHELL;
  }
  const roots = [
    path.join(process.env.HOME || "", "Library", "Caches", "ms-playwright"),
    path.join(process.env.HOME || "", ".cache", "ms-playwright"),
  ];
  for (const root of roots) {
    if (!fs.existsSync(root)) continue;
    const versions = fs.readdirSync(root).filter((n) => n.startsWith("chromium_headless_shell-")).sort().reverse();
    for (const version of versions) {
      for (const candidate of [
        ["chrome-headless-shell-mac-arm64", "chrome-headless-shell"],
        ["chrome-headless-shell-mac-x64", "chrome-headless-shell"],
        ["chrome-headless-shell-linux64", "chrome-headless-shell"],
      ]) {
        const exe = path.join(root, version, ...candidate);
        if (fs.existsSync(exe)) return exe;
      }
    }
  }
  return "chrome-headless-shell";
}
const EXE = findChromium();

fs.mkdirSync(OUT, { recursive: true });
const failures = [];

function check(name, ok, detail) {
  if (!ok) failures.push(`${name}: ${detail}`);
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail ? ` — ${detail}` : ""}`);
}

async function waitForServer(timeoutMs = 30000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    try {
      const response = await fetch(BASE + "api/scenarios");
      if (response.ok) return;
    } catch {
      /* not up yet */
    }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`server did not answer on ${BASE}`);
}

(async () => {
  if (!fs.existsSync(BIN)) {
    console.error(`missing ${BIN}; run: cargo build --release --bin think-tank-ui`);
    process.exit(2);
  }
  fs.rmSync(OUT, { recursive: true, force: true });
  fs.mkdirSync(OUT, { recursive: true });

  const server = spawn(BIN, [], {
    env: { ...process.env, THINK_TANK_UI_PORT: String(PORT) },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let serverLog = "";
  server.stdout.on("data", (chunk) => (serverLog += chunk));
  server.stderr.on("data", (chunk) => (serverLog += chunk));

  try {
    await waitForServer();
    const browser = await chromium.launch({
      executablePath: EXE,
      headless: true,
      args: ["--force-color-profile=srgb"],
    });

    const capture = async (name, viewport, prepare, options = {}) => {
      const context = await browser.newContext({
        viewport,
        deviceScaleFactor: options.dpr || 1,
        reducedMotion: options.reducedMotion || "no-preference",
      });
      const page = await context.newPage();
      await page.goto(BASE + "?scenario=" + (options.scenario || "converge"), { waitUntil: "networkidle" });
      await page.waitForSelector(".hero h1", { timeout: 20000 });
      await page.waitForTimeout(500);
      if (prepare) await prepare(page);
      await page.waitForTimeout(250);
      await page.screenshot({ path: path.join(OUT, `${name}.png`), fullPage: !!options.full });
      const state = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        innerWidth: window.innerWidth,
        hero: !!document.querySelector(".hero h1"),
        outcome: !!document.querySelector(".hero .plain-why")?.textContent.trim(),
        introOpen: !!document.querySelector("details.intro")?.open,
        techClosed: !document.querySelector("details.tech")?.open,
        legend: document.querySelectorAll(".legend li").length,
        heroFont: getComputedStyle(document.querySelector(".hero h1")).fontFamily,
        focus: (() => {
          const el = document.querySelector(".rail-step");
          el.focus();
          const cs = getComputedStyle(el);
          return { width: cs.outlineWidth, color: cs.outlineColor };
        })(),
        tabs: [...document.querySelectorAll('[role="tab"]')].map((t) => t.tabIndex),
        tabpanel: !!document.querySelector('[role="tabpanel"]'),
        fonts: [...document.fonts].filter((f) => f.status === "loaded").map((f) => f.family),
        tooltipStops: [...document.querySelectorAll(".tip")].filter((el) => el.tabIndex >= 0).length,
        bars: [...document.querySelectorAll(".chart .bar")].map((el) => el.tabIndex),
        barFocus: (() => {
          const bar = document.querySelector(".chart .bar");
          if (!bar) return null;
          bar.focus();
          return getComputedStyle(bar.querySelector("rect")).strokeWidth;
        })(),
        smallest: Math.min(
          ...[...document.querySelectorAll("body *")]
            .filter((el) => el.textContent.trim() && el.getBoundingClientRect().width > 0)
            .map((el) => parseFloat(getComputedStyle(el).fontSize))
            .filter((n) => Number.isFinite(n))
        ),
      }));
      await context.close();
      check(`${name} · no horizontal overflow`, state.scrollWidth <= state.innerWidth + 1, `${state.scrollWidth} > ${state.innerWidth}`);
      return state;
    };

    const wide = await capture("01-wide", { width: 1440, height: 900 });
    check("hero exists", wide.hero, "missing .hero h1");
    check("plain-language outcome line is present", wide.outcome, "missing .hero .plain-why");
    check("beginner guide is open by default", wide.introOpen, "details.intro is not open");
    check("technical details start collapsed", wide.techClosed, "details.tech is open");
    check("legend names all five participants", wide.legend === 5, `${wide.legend} legend entries`);
    check("display face is Archivo", /Archivo/.test(wide.heroFont), wide.heroFont);
    check("focus ring is the brass token", wide.focus.width === "2px" && wide.focus.color === "rgb(230, 180, 92)", JSON.stringify(wide.focus));
    check("tablist is roving", wide.tabs.filter((n) => n === 0).length === 1, JSON.stringify(wide.tabs));
    check("tabpanel is labelled", wide.tabpanel, "missing role=tabpanel");
    check("smallest type is >= 10px", wide.smallest >= 10, `${wide.smallest}px`);
    check("fonts actually loaded", wide.fonts.length >= 2, wide.fonts.join(","));
    check("tooltips are not tab stops", wide.tooltipStops === 0, `${wide.tooltipStops} focusable tips`);
    check("chart bars are focusable", wide.bars.length > 0 && wide.bars.every((n) => n === 0), JSON.stringify(wide.bars));
    check("chart bars take the focus stroke", wide.barFocus === "3px", String(wide.barFocus));

    await capture("02-wide-retina", { width: 1440, height: 900 }, null, { dpr: 2 });
    await capture("03-rail-researcher", { width: 1440, height: 900 }, (p) => p.click('[data-go="1:researcher"]'));
    await capture("04-arbiter", { width: 1440, height: 900 }, (p) => p.click('[data-go="1:arbiter"]'));
    await capture("05-technical-details", { width: 1440, height: 900 }, async (p) => {
      await p.click("details.tech > summary");
      await p.waitForTimeout(150);
      await p.click('[data-tab="settings"]');
    });
    await capture("06-hover", { width: 1440, height: 900 }, (p) => p.hover('[data-go="1:skeptic"]'));
    await capture("07-short-1280x560", { width: 1280, height: 560 });
    await capture("08-mid-768", { width: 768, height: 1024 });
    await capture("09-narrow-390", { width: 390, height: 844 });
    await capture("10-wide-1920", { width: 1920, height: 1080 });
    await capture("11-forced", { width: 1440, height: 900 }, null, { scenario: "forced" });

    // Keyboard: arrow keys move the selected tab, arrows move the step selection.
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const page = await context.newPage();
    await page.goto(BASE + "?scenario=converge", { waitUntil: "networkidle" });
    await page.waitForSelector(".hero h1");
    await page.click("details.tech > summary");
    await page.waitForTimeout(120);
    await page.focus('[role="tab"]');
    await page.keyboard.press("ArrowRight");
    await page.waitForTimeout(120);
    check("arrow moves the tab selection", await page.evaluate(() => document.activeElement?.dataset?.tab === "settings"), await page.evaluate(() => document.activeElement?.dataset?.tab));
    await page.click('[data-go="1:researcher"]');
    await page.keyboard.press("ArrowRight");
    check("arrow moves the step selection", await page.evaluate(() => document.querySelector(".rail-step.on")?.dataset.go) === "1:skeptic", await page.evaluate(() => document.querySelector(".rail-step.on")?.dataset.go));
    await context.close();

    // Reduced motion: transitions collapse, but stepping still works.
    await capture("12-reduced-motion", { width: 1440, height: 900 }, null, { reducedMotion: "reduce" });
    const rmContext = await browser.newContext({ viewport: { width: 1440, height: 900 }, reducedMotion: "reduce" });
    const rmPage = await rmContext.newPage();
    await rmPage.goto(BASE + "?scenario=converge", { waitUntil: "networkidle" });
    await rmPage.waitForSelector(".hero h1");
    const duration = await rmPage.evaluate(() => getComputedStyle(document.querySelector(".node rect")).transitionDuration);
    check("reduced motion collapses transitions", parseFloat(duration) < 0.01, duration);
    await rmContext.close();

    await browser.close();
  } finally {
    server.kill("SIGTERM");
    await new Promise((resolve) => setTimeout(resolve, 300));
    if (server.exitCode === null) server.kill("SIGKILL");
    fs.writeFileSync(path.join(OUT, "server.log"), serverLog);
  }

  if (failures.length) {
    console.error(`\n${failures.length} failure(s):`);
    for (const failure of failures) console.error(" - " + failure);
    process.exit(1);
  }
  console.log(`\nall checks passed; screenshots in ${OUT}`);
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
