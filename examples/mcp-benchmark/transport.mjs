// The same stateless HTTP transport used by the DraftNook MCP integration tests.
import fs from 'node:fs'
import { resolve } from 'node:path'
import { get_encoding } from 'tiktoken'
const mode = process.argv[2]
const { DRAFTNOOK_TOKEN: token, DRAFTNOOK_URL: url, DRAFTNOOK_OUTPUT: output } = process.env
if (!token || !url || !output) throw Error('Start the client through npm run benchmark.')
const endpoint = { agent: '/agent', compact: '/scene', script: '/script' }[mode] ?? ''
const calls = []
const enc = get_encoding('o200k_base')
function count(item) {
  return enc.encode_ordinary(typeof item === 'string' ? item : JSON.stringify(item)).length
}
const headers = {
  Authorization: 'Bearer ' + token,
  'Content-Type': 'application/json',
  Accept: 'application/json, text/event-stream',
  'MCP-Protocol-Version': '2025-06-18',
}
let id = 0
async function rpc(method, params) {
  const request = { jsonrpc: '2.0', id: ++id, method, params }
  const resp = await fetch(url + endpoint, {
    method: 'POST',
    headers,
    body: JSON.stringify(request),
    redirect: 'error',
  })
  if (!resp.ok) throw Error(method + ' failed with HTTP ' + resp.status)
  const reply = await resp.json()
  if (reply.error) throw Error(reply.error.message)
  if (reply.result.isError) throw Error(params.name + ' failed. ' + reply.result.content[0].text)
  return { request, reply }
}

async function call(name, args, verify = false) {
  const params = { name, arguments: args }
  const { request, reply } = await rpc('tools/call', params)
  const { content } = reply.result
  const txt = content.find((c) => c.type === 'text')?.text ?? ''
  // Scripts are answered with lines instead of JSON.
  const result = mode === 'script' ? txt : JSON.parse(txt)
  const img = content.find((c) => c.type === 'image')
  if (img) fs.writeFileSync(resolve(output, 'live.png'), Buffer.from(img.data, 'base64'))
  if (result.missing) throw Error(JSON.stringify(result.missing))
  calls.push({
    name,
    verify,
    sent: count(params),
    received: count(txt),
    wireRequest: count(request),
    wireReply: img ? null : count(reply),
  })
  return result
}
const init = await rpc('initialize', {
  protocolVersion: '2025-06-18',
  capabilities: {},
  clientInfo: { name: 'benchmark', version: '1' },
})
const instructions = count(init.reply.result.instructions)
export { call, calls, count, rpc, output, endpoint, instructions }
