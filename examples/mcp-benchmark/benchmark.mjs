import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync, readdirSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { deepStrictEqual, ok } from 'node:assert/strict'
import { get_encoding } from 'tiktoken'

mkdirSync('runs', { recursive: true })
const run = mkdtempSync('runs/comparison-')
const results = []
let expected
for (const mode of ['default', 'shallow', 'ids', 'agent', 'compact', 'script']) {
  const dir = run + '/' + mode
  const child = spawnSync(
    'cargo',
    [
      'run',
      '--quiet',
      '--locked',
      '-p',
      'draftnook-mcp',
      '--example',
      'measure',
      '--',
      dir,
      process.execPath,
      'client.mjs',
      mode,
    ],
    { stdio: 'inherit' },
  )
  if (child.error) throw child.error
  if (child.status !== 0) throw Error('Failed to build ' + mode)
  const read = (f) => readFileSync(dir + '/' + f)
  const report = JSON.parse(read('counts.json'))
  const hashes = {}
  for (const file of ['design.dnk', 'live.png', 'reopened.png', 'layers.json']) {
    hashes[file] = createHash('sha256').update(read(file)).digest('hex')
  }
  deepStrictEqual(hashes['live.png'], hashes['reopened.png'])
  expected ??= hashes
  deepStrictEqual(hashes, expected, mode + ' changed the design')
  deepStrictEqual(report.check, mode === 'script' ? 'no problems' : { items: [] })
  results.push(report)
}
for (const short of results.slice(3)) ok(short.writes < results[2].writes)
const nodes = Object.values(JSON.parse(readFileSync(run + '/compact/layers.json')).nodes)
const enc = get_encoding('o200k_base')
const source = (file) => enc.encode_ordinary(readFileSync(file, 'utf8')).length
const artwork = readdirSync('assets')
  .filter((f) => f.endsWith('.svg'))
  .reduce((n, f) => n + source('assets/' + f), 0)
const report = {
  layers: nodes.length,
  text: nodes.filter((node) => node.kind.Text).length,
  source: { artwork, scene: source('scene.json'), script: source('scene.txt') },
  hashes: expected,
  results,
}
writeFileSync(run + '/results.json', JSON.stringify(report, null, 2) + '\n')
console.table(
  results.map(({ mode, writes, catalog, verification, total }) => ({
    mode,
    writes,
    catalog,
    verification,
    total,
  })),
)
console.log('Identical files and renders in ' + run)
