#!/usr/bin/env node
/**
 * Fail when the client build ships standing-answers content, a reference to it,
 * or a sample catalog title, organisation or name from the test fixture.
 * Reports file and marker only, never the matched values.
 *
 * Run after a build: node scripts/ci-client-leak.mjs [dir]
 * dir defaults to $WEB_DIST, then apps/desktop/dist-web. Use apps/desktop/dist for the desktop bundle.
 * --deployment checks every file and the extra fixture strings used for the public web deploy.
 * --deployment-synthetic runs those checks without rejecting a synthetic pool.
 */
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { BUNDLED_CATALOG } from '../apps/web/tests/fixtures/direction-catalog.fixture.ts'

export const SCHEMA_KEYS = [
  'office_days_ok',
  'background_check_consent',
  'interview_recording_consent',
  'filler_policy',
  'self_ratings',
  'flag_reviewed',
  'pack_defaults',
  'relocation',
  'start_date',
]
export const SCHEMA_KEY_THRESHOLD = 3

const TEXT_FILE = /\.(js|mjs|cjs|html|json|map|webmanifest|txt|css|svg|xml|md|yml|yaml|csv|ts)$/
const IDENTIFIER = /\bSTANDING_ANSWERS\b/
const PATH = /standing-answers/i
const CATALOG_MARKER = 'sample catalog entry'
const FIXTURE_MARKER = 'fixture marker'
const SYNTHETIC_MARKER = 'synthetic pool'
const SYNTHETIC_POOL = /v0-synthetic|synthetic-\d{4}|"version":\s*"[^"]*synthetic/i
const MOVE_FIELDS = ['title', 'organisation', 'organization', 'provider', 'name', 'id', 'source', 'reason', 'url', 'publicProfileUrl']
const FIXTURE_MARKERS = ['Test Catalog Fixture', 'fixture-catalog-source', 'direction-catalog.fixture', 'BUNDLED_CATALOG']

export function catalogDistinctiveStrings(catalog = BUNDLED_CATALOG) {
  const strings = []
  for (const entry of catalog) {
    const move = entry.move
    if (typeof move.title === 'string' && move.title.length > 0) strings.push(move.title)
    if ('organisation' in move && typeof move.organisation === 'string' && move.organisation.length > 0) {
      strings.push(move.organisation)
    }
    if ('provider' in move && typeof move.provider === 'string' && move.provider.length > 0) {
      strings.push(move.provider)
    }
  }
  return [...new Set(strings)]
}

export function catalogDeploymentStrings(catalog = BUNDLED_CATALOG) {
  const strings = [...FIXTURE_MARKERS]
  for (const entry of catalog) {
    const move = entry.move
    for (const field of MOVE_FIELDS) {
      const value = move[field]
      if (typeof value === 'string' && value.length > 0) strings.push(value)
    }
  }
  return [...new Set(strings)]
}

const CATALOG_STRINGS = catalogDistinctiveStrings()
const DEPLOYMENT_STRINGS = catalogDeploymentStrings()

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) walk(path, out)
    else out.push(path)
  }
  return out
}

function propertyPattern(key) {
  return new RegExp(`(?:^|[^\\w$])["'\\\\]*${key}["'\\\\]*\\s*\\??\\s*:`)
}

const keyPatterns = SCHEMA_KEYS.map((key) => [key, propertyPattern(key)])

function decodeEscapes(text) {
  return text
    .replace(/\\u([0-9a-fA-F]{4})/g, (_, hex) => String.fromCharCode(Number.parseInt(hex, 16)))
    .replace(/\\x([0-9a-fA-F]{2})/g, (_, hex) => String.fromCharCode(Number.parseInt(hex, 16)))
    .replace(/\\\//g, '/')
}

function haystacks(text, deployment) {
  if (!deployment) return [text]
  const decoded = decodeEscapes(text)
  return [text, decoded, text.toLowerCase(), decoded.toLowerCase()]
}

function includesNeedle(text, needle, deployment) {
  if (!deployment) return text.includes(needle)
  const lower = needle.toLowerCase()
  return haystacks(text, true).some((view) => view.toLowerCase().includes(lower))
}

function scanText(file, text, deployment, allowSynthetic, findings) {
  if (IDENTIFIER.test(text) || (deployment && /\bSTANDING_ANSWERS\b/i.test(text))) {
    findings.push({ file, marker: 'STANDING_ANSWERS identifier' })
  }
  if (PATH.test(text)) findings.push({ file, marker: 'standing-answers path' })
  const views = haystacks(text, deployment)
  const keys = keyPatterns.filter(([, re]) => views.some((view) => re.test(view))).map(([key]) => key)
  if (keys.length >= SCHEMA_KEY_THRESHOLD) {
    findings.push({ file, marker: `standing-answers schema keys (${keys.join(', ')})` })
  }
  if (CATALOG_STRINGS.some((value) => text.includes(value))) {
    findings.push({ file, marker: CATALOG_MARKER })
  }
  if (!deployment) return
  if (DEPLOYMENT_STRINGS.some((value) => includesNeedle(text, value, true))) {
    findings.push({ file, marker: FIXTURE_MARKER })
  }
  if (!allowSynthetic) {
    const decoded = decodeEscapes(text)
    if (SYNTHETIC_POOL.test(text) || SYNTHETIC_POOL.test(decoded)) {
      findings.push({ file, marker: SYNTHETIC_MARKER })
    }
    if (file === 'pool.json' || file.endsWith('/pool.json')) {
      try {
        const parsed = JSON.parse(text)
        if (parsed && typeof parsed.version === 'string' && parsed.version.toLowerCase().includes('synthetic')) {
          findings.push({ file, marker: SYNTHETIC_MARKER })
        }
      } catch {
        findings.push({ file, marker: SYNTHETIC_MARKER })
      }
    }
  }
}

export function scanDir(dir, options = {}) {
  const deployment = options.deployment === true
  const allowSynthetic = options.allowSynthetic === true
  const findings = []
  if (deployment && (BUNDLED_CATALOG.length === 0 || DEPLOYMENT_STRINGS.length === 0)) {
    findings.push({ file: '.', marker: 'empty fixture catalog' })
    return findings
  }
  for (const path of walk(dir)) {
    const file = relative(dir, path)
    if (PATH.test(file)) findings.push({ file, marker: 'standing-answers path in file name' })
    if (!deployment && !TEXT_FILE.test(path)) continue
    const text = readFileSync(path, 'utf8')
    scanText(file, text, deployment, allowSynthetic, findings)
  }
  return findings
}

function parseArgs(argv) {
  const deploymentSynthetic = argv.includes('--deployment-synthetic')
  const deployment = deploymentSynthetic || argv.includes('--deployment')
  const dirArg = argv.find((arg) => !arg.startsWith('--'))
  return { deployment, allowSynthetic: deploymentSynthetic, dirArg }
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..')
  const { deployment, allowSynthetic, dirArg } = parseArgs(process.argv.slice(2))
  const dist = resolve(root, dirArg || process.env.WEB_DIST || 'apps/desktop/dist-web')
  const label = relative(root, dist) || dist
  if (!existsSync(dist)) {
    console.error(`ci-client-leak: ${label} is missing. Build it first.`)
    process.exit(1)
  }
  const findings = scanDir(dist, { deployment, allowSynthetic })
  if (findings.length > 0) {
    for (const { file, marker } of findings) console.error(`  ${file}: ${marker}`)
    const catalog = findings.filter((finding) => finding.marker === CATALOG_MARKER || finding.marker === FIXTURE_MARKER).length
    const synthetic = findings.filter((finding) => finding.marker === SYNTHETIC_MARKER).length
    const standing = findings.length - catalog - synthetic
    if (standing > 0) {
      console.error(`FAIL: ${label} ships standing-answers content (${standing} finding(s))`)
    }
    if (catalog > 0) {
      console.error(`FAIL: ${label} ships sample catalog entries (${catalog} finding(s))`)
    }
    if (synthetic > 0) {
      console.error(`FAIL: ${label} ships a synthetic pool (${synthetic} finding(s))`)
    }
    process.exit(1)
  }
  if (deployment) console.log(`OK: ${label} passed the deployment leak check`)
  else console.log(`OK: ${label} has no standing-answers content or sample catalog entries`)
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main()
