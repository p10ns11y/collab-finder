#!/usr/bin/env node
/**
 * Fail when the client build ships standing-answers content, a reference to it,
 * or a sample catalog title, organisation or name from the test fixture.
 * Reports file and marker only, never the matched values.
 *
 * Run after a build: node scripts/ci-client-leak.mjs [dir]
 * dir defaults to $WEB_DIST, then apps/desktop/dist-web. Use apps/desktop/dist for the desktop bundle.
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

const CATALOG_STRINGS = catalogDistinctiveStrings()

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

export function scanDir(dir) {
  const findings = []
  for (const path of walk(dir)) {
    const file = relative(dir, path)
    if (PATH.test(file)) findings.push({ file, marker: 'standing-answers path in file name' })
    if (!TEXT_FILE.test(path)) continue
    const text = readFileSync(path, 'utf8')
    if (IDENTIFIER.test(text)) findings.push({ file, marker: 'STANDING_ANSWERS identifier' })
    if (PATH.test(text)) findings.push({ file, marker: 'standing-answers path' })
    const keys = keyPatterns.filter(([, re]) => re.test(text)).map(([key]) => key)
    if (keys.length >= SCHEMA_KEY_THRESHOLD) {
      findings.push({ file, marker: `standing-answers schema keys (${keys.join(', ')})` })
    }
    if (CATALOG_STRINGS.some((value) => text.includes(value))) {
      findings.push({ file, marker: CATALOG_MARKER })
    }
  }
  return findings
}

function main() {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..')
  const dist = resolve(root, process.argv[2] || process.env.WEB_DIST || 'apps/desktop/dist-web')
  const label = relative(root, dist) || dist
  if (!existsSync(dist)) {
    console.error(`ci-client-leak: ${label} is missing. Build it first.`)
    process.exit(1)
  }
  const findings = scanDir(dist)
  if (findings.length > 0) {
    for (const { file, marker } of findings) console.error(`  ${file}: ${marker}`)
    const catalog = findings.filter((finding) => finding.marker === CATALOG_MARKER).length
    const standing = findings.length - catalog
    if (standing > 0) {
      console.error(`FAIL: ${label} ships standing-answers content (${standing} finding(s))`)
    }
    if (catalog > 0) {
      console.error(`FAIL: ${label} ships sample catalog entries (${catalog} finding(s))`)
    }
    process.exit(1)
  }
  console.log(`OK: ${label} has no standing-answers content or sample catalog entries`)
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main()
