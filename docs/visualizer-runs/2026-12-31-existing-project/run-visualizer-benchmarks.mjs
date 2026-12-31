#!/usr/bin/env node
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createRequire } from "node:module";

const repoRoot = process.cwd();
const require = createRequire(resolve(repoRoot, "apps/web/package.json"));
const { chromium } = require("@playwright/test");

const BUILDING_PROMPT =
  "App that draws building plans, 2D and 3D with surrounding weather and seasonal light and wind and other environmental and interior details";
const COLLAB_CHANGE =
  "On the Discover screen, add a Quick Intake card above the opportunity empty state where you can enter a role title or URL, choose a priority (High, Normal, Watch), and click Stage Role to add it to a local staged-roles list with remove buttons so the browser preview is immediately useful offline, keeping desktop 1280px and mobile 390px clean with zero horizontal overflow.";

const MODE = process.argv[2] || "all"; // "building" | "collab" | "all"
const OUT_ROOT = resolve(repoRoot, "docs/spike");
mkdirSync(OUT_ROOT, { recursive: true });

function freePort() {
  return new Promise((resolvePort, reject) => {
    const srv = createServer();
    srv.listen(0, "127.0.0.1", () => {
      const addr = srv.address();
      const port = typeof addr === "object" && addr ? addr.port : 0;
      srv.close(() => resolvePort(port));
    });
    srv.on("error", reject);
  });
}

async function waitForHttp(url, timeoutMs = 15_000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      // retry
    }
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

async function waitForJourney(baseUrl, predicate, label, opts = {}) {
  const timeoutMs = opts.timeoutMs ?? 600_000;
  const projectId = opts.projectId;
  const query = projectId ? `?projectId=${encodeURIComponent(projectId)}` : "";
  const start = Date.now();
  let lastSig = "";
  while (Date.now() - start < timeoutMs) {
    const res = await fetch(`${baseUrl}/runner/journey${query}`);
    const payload = await res.json();
    const j = payload.journey;
    if (j) {
      const sig = `${j.stage}|${j.si.working}|${j.si.liveActivity}|${j.statusLine}`;
      if (sig !== lastSig) {
        lastSig = sig;
        const sec = Math.round((Date.now() - start) / 1000);
        process.stderr.write(`[${label} +${sec}s] ${j.stage}: ${j.statusLine}${j.si.liveActivity ? ` (${j.si.liveActivity})` : ""}\n`);
      }
      if (j.stage === "failed") {
        let failBody = "";
        try {
          const fr = await fetch(`${baseUrl}/runner/journey/artifacts/failure.json${query}`);
          if (fr.ok) failBody = await fr.text();
        } catch {}
        throw new Error(`Journey failed at ${j.failedAtStage}: ${j.error}\n${failBody}`);
      }
      if (predicate(j)) return j;
    }
    await new Promise((r) => setTimeout(r, 500));
  }
  throw new Error(`Timeout waiting for ${label} (last: ${lastSig})`);
}

async function downloadArtifact(baseUrl, name, destPath, projectId) {
  const query = projectId ? `?projectId=${encodeURIComponent(projectId)}` : "";
  const res = await fetch(`${baseUrl}/runner/journey/artifacts/${encodeURIComponent(name)}${query}`);
  if (!res.ok) return false;
  mkdirSync(resolve(destPath, ".."), { recursive: true });
  const buf = Buffer.from(await res.arrayBuffer());
  writeFileSync(destPath, buf);
  return true;
}

async function main() {
  const binPath = resolve(repoRoot, "packages/cli/dist/bin.js");
  const dataDir = mkdtempSync(join(tmpdir(), "visualizer-bench-"));
  const port = await freePort();
  const baseUrl = `http://127.0.0.1:${port}`;

  const server = spawn(process.execPath, [binPath, "start", "--no-open", "--port", String(port)], {
    cwd: repoRoot,
    env: {
      ...process.env,
      VISUALIZER_DATA_DIR: dataDir,
      VISUALIZER_FOLDER_PICKER: "manual",
      VISUALIZER_JOURNEY_ACP: "opencode",
      VISUALIZER_JOURNEY_ACP_MODEL: "opencode/iceman-free",
    },
    stdio: ["ignore", "pipe", "pipe"],
  });

  let stderr = "";
  server.stderr.on("data", (c) => (stderr += c.toString()));

  let browser;
  const summary = {
    harness: "opencode",
    model: "opencode/iceman-free",
    building: null,
    collab: null,
  };

  try {
    await waitForHttp(`${baseUrl}/runner/agents`);
    browser = await chromium.launch({
      headless: true,
      args: [
        "--use-gl=angle",
        "--use-angle=swiftshader",
        "--enable-webgl",
        "--enable-unsafe-swiftshader",
        "--ignore-gpu-blocklist",
      ],
    });
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();

    // =========================================================================
    // BENCHMARK 1: BUILDING PLAN STUDIO THROUGH VISUALIZER
    // =========================================================================
    if (MODE === "all" || MODE === "building") {
      const bOut = join(OUT_ROOT, "building-plan-studio");
      rmSync(bOut, { recursive: true, force: true });
      mkdirSync(join(bOut, "screenshots"), { recursive: true });
      mkdirSync(join(bOut, "diagrams"), { recursive: true });
      mkdirSync(join(bOut, "design"), { recursive: true });
      mkdirSync(join(bOut, "artifacts"), { recursive: true });

      await page.goto(baseUrl, { waitUntil: "networkidle" });
      const promptBox = page.getByRole("textbox", { name: "Describe the idea" });
      await promptBox.waitFor({ state: "visible" });
      await page.screenshot({ path: join(bOut, "screenshots", "stage-1-start-1280.png") });

      const tStart = Date.now();
      await promptBox.fill(BUILDING_PROMPT);
      await promptBox.press("Enter");

      // Stage 2: Understanding
      const understood = await waitForJourney(
        baseUrl,
        (j) => j.stage === "understanding" && j.plan.length > 0 && !j.si.working,
        "b-understanding",
      );
      const pid = understood.projectId;
      await fetch(`${baseUrl}/runner/journey/pause`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ paused: true, projectId: pid }),
      });
      await page.locator('[data-slot="stage-understanding"]').waitFor({ state: "visible", timeout: 10_000 });
      await page.waitForTimeout(250);
      await page.screenshot({ path: join(bOut, "screenshots", "stage-2-understanding-1280.png") });
      await fetch(`${baseUrl}/runner/journey/advance`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ projectId: pid }),
      });

      // Stage 3: Shaping
      const shaped = await waitForJourney(
        baseUrl,
        (j) => j.stage === "shaping" && Boolean(j.architecture) && !j.si.working,
        "b-shaping",
        { projectId: pid },
      );
      await fetch(`${baseUrl}/runner/journey/pause`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ paused: true, projectId: pid }),
      });
      await page.locator('[data-slot="stage-shaping"]').waitFor({ state: "visible", timeout: 10_000 });
      await page.waitForTimeout(350);
      await page.screenshot({ path: join(bOut, "screenshots", "stage-3-shaping-1280.png") });
      await fetch(`${baseUrl}/runner/journey/advance`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ projectId: pid }),
      });

      // Stage 4: Design
      const designed = await waitForJourney(
        baseUrl,
        (j) => j.stage === "designing" && j.candidates.length > 0 && !j.si.working,
        "b-designing",
        { projectId: pid, timeoutMs: 420_000 },
      );
      await fetch(`${baseUrl}/runner/journey/pause`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ paused: true, projectId: pid }),
      });
      await page.locator('[data-slot="stage-designing"]').waitFor({ state: "visible", timeout: 10_000 });
      await page.waitForTimeout(450);
      await page.screenshot({ path: join(bOut, "screenshots", "stage-4-designing-1280.png") });
      await fetch(`${baseUrl}/runner/journey/advance`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ projectId: pid }),
      });

      // Stage 5: Building
      await waitForJourney(baseUrl, (j) => j.stage === "building", "b-building", { projectId: pid, timeoutMs: 60_000 });
      await page.locator('[data-slot="stage-building"]').waitFor({ state: "visible", timeout: 10_000 });
      await page.waitForTimeout(1000);
      await page.screenshot({ path: join(bOut, "screenshots", "stage-5-building-1280.png") });

      // Stage 6: Running (includes multi-file build + verify + revise)
      const running = await waitForJourney(
        baseUrl,
        (j) => j.stage === "running" && j.app.status === "running",
        "b-running",
        { projectId: pid, timeoutMs: 900_000 },
      );
      const totalElapsedMs = Date.now() - tStart;

      await page.locator('[data-slot="folder-preview"]').waitFor({ state: "visible", timeout: 15_000 });
      await page.waitForTimeout(1200);
      await page.screenshot({ path: join(bOut, "screenshots", "stage-6-running-1280.png") });

      // Standalone captures of the generated app at 1280 (Split), 1280 (3D/weather), and 390 (Mobile)
      const appCtx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
      const appPage = await appCtx.newPage();
      const appPageErrs = [];
      const appConsoleErrs = [];
      appPage.on("pageerror", (e) => appPageErrs.push(e.message));
      appPage.on("console", (m) => {
        if (m.type() === "error") appConsoleErrs.push(m.text());
      });
      await appPage.goto(running.app.url, { waitUntil: "domcontentloaded", timeout: 25_000 });
      await appPage.waitForTimeout(2000);
      const ov1280 = await appPage.evaluate(() => Math.max(0, document.documentElement.scrollWidth - window.innerWidth));
      await appPage.screenshot({ path: join(bOut, "screenshots", "app-desktop-1280.png") }); // pre-push-allow: screenshot filename

      const btn3d = appPage.getByRole("button", { name: /^(?:3D View|3D|Perspective)/i }).first();
      if (await btn3d.isVisible().catch(() => false)) {
        await btn3d.click().catch(() => {});
        await appPage.waitForTimeout(700);
      }
      const btnSeason = appPage.getByRole("button", { name: /^(?:Autumn|Winter|Spring)/i }).first();
      if (await btnSeason.isVisible().catch(() => false)) {
        await btnSeason.click().catch(() => {});
        await appPage.waitForTimeout(400);
      }
      const btnWeather = appPage.getByRole("button", { name: /^(?:Rain|Overcast|Snow)/i }).first();
      if (await btnWeather.isVisible().catch(() => false)) {
        await btnWeather.click().catch(() => {});
        await appPage.waitForTimeout(800);
      }
      await appPage.screenshot({ path: join(bOut, "screenshots", "app-3d-weather-1280.png") });

      await appPage.setViewportSize({ width: 390, height: 844 });
      await appPage.waitForTimeout(700);
      const ov390 = await appPage.evaluate(() => Math.max(0, document.documentElement.scrollWidth - window.innerWidth));
      await appPage.screenshot({ path: join(bOut, "screenshots", "app-mobile-390.png") });
      await appCtx.close();

      // Export ALL generated artifacts from Visualizer into docs/spike/building-plan-studio/
      await downloadArtifact(baseUrl, "architecture.svg", join(bOut, "diagrams", "architecture.svg"), pid);
      await downloadArtifact(baseUrl, "architecture.mmd", join(bOut, "diagrams", "architecture.mmd"), pid);
      await downloadArtifact(baseUrl, "system-spec.json", join(bOut, "diagrams", "system-spec.json"), pid);
      await downloadArtifact(baseUrl, "flow-graph.json", join(bOut, "diagrams", "flow-graph.json"), pid);
      await downloadArtifact(baseUrl, "plan.json", join(bOut, "artifacts", "plan.json"), pid);
      await downloadArtifact(baseUrl, "design-candidates.json", join(bOut, "artifacts", "design-candidates.json"), pid);
      await downloadArtifact(baseUrl, "decisions.jsonl", join(bOut, "artifacts", "decisions.jsonl"), pid);
      await downloadArtifact(baseUrl, "handoff.json", join(bOut, "artifacts", "handoff.json"), pid);
      await downloadArtifact(baseUrl, "acp-trace.json", join(bOut, "artifacts", "acp-trace.json"), pid);
      await downloadArtifact(baseUrl, "design/direction.md", join(bOut, "design", "direction.md"), pid);

      for (const cand of running.candidates) {
        const htmlRes = await fetch(
          `${baseUrl}/runner/journey/candidate/${encodeURIComponent(cand.id)}?projectId=${encodeURIComponent(pid)}`,
        );
        if (htmlRes.ok) {
          const dest = join(bOut, "design", "candidates", cand.id, "index.html");
          mkdirSync(resolve(dest, ".."), { recursive: true });
          writeFileSync(dest, await htmlRes.text(), "utf8");
        }
      }
      for (const art of running.artifacts) {
        if (art.kind === "screenshot") {
          await downloadArtifact(baseUrl, art.name, join(bOut, "screenshots", art.name), pid);
        }
      }

      const tracePath = join(bOut, "artifacts", "acp-trace.json");
      const acpTrace = existsSync(tracePath) ? JSON.parse(readFileSync(tracePath, "utf8")) : { turns: [] };

      summary.building = {
        title: running.title,
        stack: running.stack,
        totalElapsedSec: +(totalElapsedMs / 1000).toFixed(1),
        siTurns: running.si.turnsCompleted,
        acpTurnBreakdown: acpTrace.turns.map((t) => ({
          turn: t.turn,
          stage: t.stage,
          durationSec: +(t.durationMs / 1000).toFixed(1),
          promptChars: t.promptChars,
          replyChars: t.replyChars,
          imagesAttached: t.imagesAttached,
          toolCallsCount: t.toolCallsCount,
        })),
        codeFilesCount: running.artifacts.filter((a) => a.kind === "code").length,
        designFilesCount: running.artifacts.filter((a) => a.kind === "design").length,
        architectureNodes: shaped.architecture?.nodes.length ?? 0,
        architecturePreset: shaped.architecture?.preset ?? "editorial",
        candidates: designed.candidates.map((c) => ({ id: c.id, name: c.name, previewPath: c.previewPath })),
        verification: running.verification,
        standaloneCheck: { ov1280, ov390, pageErrors: appPageErrs, consoleErrors: appConsoleErrs },
      };

      // Stop building project server before starting collab-finder so port resources stay clean
      await fetch(`${baseUrl}/runner/journey/act`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ action: "stop", projectId: pid }),
      });
    }

    // =========================================================================
    // BENCHMARK 2: EXISTING PROJECT (p10ns11y/collab-finder) VIA OPEN FOLDER
    // =========================================================================
    if (MODE === "all" || MODE === "collab") {
      const cOut = join(OUT_ROOT, "collab-finder");
      rmSync(cOut, { recursive: true, force: true });
      mkdirSync(join(cOut, "screenshots"), { recursive: true });
      mkdirSync(join(cOut, "diagrams"), { recursive: true });

      const collabFolder = "/tmp/collab-finder-visualizer";
      assert.ok(existsSync(collabFolder), "Expected /tmp/collab-finder-visualizer to exist");

      await page.goto(baseUrl, { waitUntil: "networkidle" });
      await page.getByRole("button", { name: "Open folder", exact: true }).click();
      const pathInput = page.getByLabel("Folder path");
      await pathInput.waitFor({ state: "visible", timeout: 5_000 });
      await pathInput.fill(collabFolder);

      const tOpenStart = Date.now();
      await page.getByRole("button", { name: "Open", exact: true }).click();
      await page.locator('[data-journey-surface="true"]').waitFor({ state: "visible", timeout: 15_000 });

      // Stage 2: Folder Understanding
      const cUnderstood = await waitForJourney(
        baseUrl,
        (j) => j.source?.kind === "folder" && j.stage === "understanding" && j.plan.length > 0 && !j.si.working,
        "c-understanding",
      );
      const cid = cUnderstood.projectId;
      await fetch(`${baseUrl}/runner/journey/pause`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ paused: true, projectId: cid }),
      });
      await page.locator('[data-slot="stage-understanding"]').waitFor({ state: "visible", timeout: 10_000 });
      await page.waitForTimeout(300);
      await page.screenshot({ path: join(cOut, "screenshots", "stage-2-understanding-1280.png") });
      await fetch(`${baseUrl}/runner/journey/advance`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ projectId: cid }),
      });

      // Stage 3: Folder Shaping (archify-lite)
      const cShaped = await waitForJourney(
        baseUrl,
        (j) => j.stage === "shaping" && Boolean(j.architecture) && !j.si.working,
        "c-shaping",
        { projectId: cid },
      );
      await fetch(`${baseUrl}/runner/journey/pause`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ paused: true, projectId: cid }),
      });
      await page.locator('[data-slot="stage-shaping"]').waitFor({ state: "visible", timeout: 10_000 });
      await page.waitForTimeout(400);
      await page.screenshot({ path: join(cOut, "screenshots", "stage-3-shaping-1280.png") });
      await downloadArtifact(baseUrl, "architecture.svg", join(cOut, "diagrams", "architecture.svg"), cid);
      await fetch(`${baseUrl}/runner/journey/advance`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ projectId: cid }),
      });

      // Stage 5: Running (baseline dev server preview)
      const cRunning = await waitForJourney(
        baseUrl,
        (j) => j.stage === "running" && j.app.status === "running",
        "c-running",
        { projectId: cid, timeoutMs: 120_000 },
      );
      const openToRunningMs = Date.now() - tOpenStart;
      await page.locator('[data-slot="folder-preview"]').waitFor({ state: "visible", timeout: 15_000 });
      await page.waitForTimeout(1000);
      await page.screenshot({ path: join(cOut, "screenshots", "stage-5-running-baseline-1280.png") });

      // Apply exact same change request via Visualizer change bar
      const tEditStart = Date.now();
      const changeBox = page.getByRole("textbox", { name: "Describe a change to make" });
      await changeBox.fill(COLLAB_CHANGE);
      await changeBox.press("Enter");

      const cEdited = await waitForJourney(
        baseUrl,
        (j) => j.stage === "running" && j.revision >= 2 && !j.si.working,
        "c-edited",
        { projectId: cid, timeoutMs: 420_000 },
      );
      const editElapsedMs = Date.now() - tEditStart;

      await page.waitForTimeout(1000);
      await page.screenshot({ path: join(cOut, "screenshots", "stage-5-running-edited-1280.png") });

      // Standalone interactive verification of the edited collab-finder live server
      const cCtx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
      const cPage = await cCtx.newPage();
      const cPageErrs = [];
      const cConsoleErrs = [];
      cPage.on("pageerror", (e) => cPageErrs.push(e.message));
      cPage.on("console", (m) => {
        if (m.type() === "error") cConsoleErrs.push(m.text());
      });
      await cPage.goto(cEdited.app.url, { waitUntil: "networkidle", timeout: 25_000 });
      await cPage.waitForTimeout(600);

      // Exercise the new Quick Intake card with the EXACT same two items as the direct run
      const input = cPage.getByPlaceholder(/role|url/i).first();
      await input.fill("Staff Systems Engineer — Example Labs");
      await cPage.getByRole("button", { name: /^High$/i }).first().click().catch(() => {});
      await cPage.getByRole("button", { name: /Stage Role/i }).first().click();
      await input.fill("https://example.org/roles/platform-lead");
      await cPage.getByRole("button", { name: /^Watch$/i }).first().click().catch(() => {});
      await cPage.getByRole("button", { name: /Stage Role/i }).first().click();
      await cPage.waitForTimeout(400);

      const ov1280 = await cPage.evaluate(() => Math.max(0, document.documentElement.scrollWidth - window.innerWidth));
      await cPage.screenshot({ path: join(cOut, "screenshots", "app-edited-desktop-1280.png") }); // pre-push-allow: screenshot filename

      await cPage.setViewportSize({ width: 390, height: 844 });
      await cPage.waitForTimeout(400);
      const ov390 = await cPage.evaluate(() => Math.max(0, document.documentElement.scrollWidth - window.innerWidth));
      await cPage.screenshot({ path: join(cOut, "screenshots", "app-edited-mobile-390.png") });

      // Test reload persistence
      await cPage.reload({ waitUntil: "networkidle" });
      await cPage.waitForTimeout(400);
      const survivedReload = await cPage.evaluate(() => document.body.innerText.includes("Staff Systems Engineer"));
      await cCtx.close();

      // Pull redacted ACP trace metadata ONLY (no collab-finder source code!)
      const traceRes = await fetch(
        `${baseUrl}/runner/journey/artifacts/acp-trace.json?projectId=${encodeURIComponent(cid)}`,
      );
      const cTrace = traceRes.ok ? await traceRes.json() : { turns: [] };

      // Check zero unsolicited artifacts inside collab-finder folder
      const noArtifactsInFolder = !existsSync(join(collabFolder, "artifacts"));

      summary.collab = {
        title: cEdited.title,
        openToRunningSec: +(openToRunningMs / 1000).toFixed(1),
        editElapsedSec: +(editElapsedMs / 1000).toFixed(1),
        siTurns: cEdited.si.turnsCompleted,
        architectureNodes: cShaped.architecture?.nodes.length ?? 0,
        architecturePreset: cShaped.architecture?.preset ?? "editorial",
        verification: cEdited.verification ?? null,
        acpTurnBreakdown: cTrace.turns.map((t) => ({
          turn: t.turn,
          stage: t.stage,
          durationSec: +(t.durationMs / 1000).toFixed(1),
          promptChars: t.promptChars,
          replyChars: t.replyChars,
          imagesAttached: t.imagesAttached,
          toolCallsCount: t.toolCallsCount,
          toolSamples: t.toolSamples,
        })),
        standaloneCheck: {
          ov1280,
          ov390,
          survivedReload,
          pageErrors: cPageErrs,
          consoleErrors: cConsoleErrs,
        },
        noArtifactsInFolder,
      };

      await fetch(`${baseUrl}/runner/journey/act`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ action: "stop", projectId: cid }),
      });
    }

    writeFileSync(join(OUT_ROOT, "benchmark-summary.json"), JSON.stringify(summary, null, 2) + "\n", "utf8");
    console.log(JSON.stringify(summary, null, 2));
  } finally {
    if (browser) await browser.close();
    server.kill("SIGTERM");
    await new Promise((r) => setTimeout(r, 800));
    rmSync(dataDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
