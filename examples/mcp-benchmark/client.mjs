import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { call, calls, count, rpc, output, endpoint, instructions } from './transport.mjs'

const { styles, layers } = JSON.parse(readFileSync('scene.json', 'utf8'))
const mode = process.argv[2]
const dir = resolve('assets')
const catalog = count((await rpc('tools/list', {})).reply.result)
let root
if (mode === 'compact' || mode === 'agent') {
  const request = { dir, styles, layers }
  writeFileSync(resolve(output, 'request.json'), JSON.stringify(request))
  const result = await call('create_scene', request)
  if (result.warnings) throw Error(JSON.stringify(result))
  root = result.ids[0]
} else if (mode === 'script') {
  const result = await call('edit', { script: readFileSync('scene.txt', 'utf8'), dir })
  // Without mistakes, the answer only has the new IDs.
  root = /^ok (\d+)/.exec(result)?.[1]
  if (!root) throw Error(result)
} else {
  const assets = []
  function expand(items, parent = []) {
    const nodes = []
    let index = 0
    function add([alias, name, x, y, ...tail]) {
      if (alias === 'asset') {
        assets.push({ parent, index, name, x, y, file: tail[0] })
      } else {
        const [kind, preset] = styles[alias] ?? [alias, {}]
        const props = { ...preset, [kind === 'text' ? 'text' : 'name']: name, x, y }
        if (typeof tail[0] === 'number') [props.width, props.height] = tail.splice(0, 2)
        if (tail[0] && !Array.isArray(tail[0])) Object.assign(props, tail.shift())
        const children = tail[0] ? expand(tail[0], [...parent, nodes.length]) : undefined
        nodes.push({ kind, props, children })
      }
      index++
    }
    for (const entry of items) {
      if (Array.isArray(entry)) add(entry)
      else
        for (const row of entry.rows) {
          let n = 0
          const fill = (v) => (Array.isArray(v) ? v.map(fill) : v === null ? row[n++] : v)
          add(fill(entry.each))
        }
    }
    return nodes
  }
  const short = mode !== 'default'
  const native = expand(layers)
  const response = await call('create_layers', {
    layers: native,
    depth: short ? 2 : undefined,
    ids_only: mode === 'ids' ? true : undefined,
  })
  // Recover just the parent IDs from the compact preorder traversal.
  const ids = response.ids?.values()
  function attach(layer, depth) {
    return {
      id: ids.next().value,
      children: depth > 0 ? layer.children?.map((child) => attach(child, depth - 1)) : undefined,
    }
  }
  const tree = ids ? native.map((layer) => attach(layer, 2)) : response
  root = tree[0].id
  for (const { parent, index, name, x, y, file } of assets) {
    const container = parent.slice(1).reduce((a, i) => a.children[i], tree[parent[0]])
    const svg = readFileSync(resolve(dir, file), 'utf8')
    await call('import_svg', {
      parent: container.id,
      index,
      name,
      x,
      y,
      svg,
      depth: short ? 0 : undefined,
    })
  }
}
// The picture is in full size, because the benchmark compares it with one of the saved file.
let check
if (mode === 'script') {
  check = await call('look', { q: `check ${root}` }, true)
  await call('look', { q: `shot ${root} scale=1` }, true)
} else {
  check = await call('check_design', { id: root }, true)
  await call('get_screenshot', { id: root, scale: 1 }, true)
}
const total = (filter) => calls.filter(filter).reduce((s, c) => s + c.sent + c.received, 0)
const writes = total((c) => !c.verify)
const verification = total((c) => c.verify)
const report = {
  mode,
  endpoint: '/mcp' + endpoint,
  instructions,
  writes,
  catalog,
  verification,
  total: writes + verification + catalog,
  check,
  calls,
}
console.log(mode, writes, report.total, JSON.stringify(check).slice(0, 200))
writeFileSync(resolve(output, 'counts.json'), JSON.stringify(report, null, 2))
