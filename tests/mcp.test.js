import {test} from 'node:test'
import assert from 'node:assert/strict'
import {randomUUID} from 'node:crypto'
import {unlink} from 'node:fs/promises'
import {Client} from '@modelcontextprotocol/sdk/client/index.js'
import {StdioClientTransport} from '@modelcontextprotocol/sdk/client/stdio.js'
import plan from '../examples/diagram.json' with {type:'json'}

test('stdio MCP: project → read → connectivity → create → verify → locate',async t=>{
  const client=new Client({name:'trace-test',version:'1.0'})
  const transport=new StdioClientTransport({command:process.execPath,args:['src/main.js','--demo']})
  await client.connect(transport)
  t.after(()=>client.close())
  async function call(name,args={}){
    const response=await client.callTool({name,arguments:args})
    assert.ok(!response.isError,response.content[0].text)
    return JSON.parse(response.content[0].text)
  }
  assert.equal((await client.listTools()).tools.length,7)
  const info=await call('project')
  assert.equal(info.mode,'demo')
  assert.match(info.reader,/Trace\.exe$/)
  assert.equal((await call('read_document',{file:'01_Power.SchDoc'})).components.length,2)
  assert.ok((await call('read_document',{file:'Aurora.PcbDoc'})).nets.includes('VBUS'))
  assert.equal((await call('read_document',{file:'Notes.txt'})).source,'fixture')
  const {digest,total,parts}=await call('connectivity',{limit:2,offset:2})
  assert.equal(total,6)
  assert.equal(parts[0].ref,'U2')
  const name='test-'+randomUUID()
  const {file}=await call('drawio_create',{name,digest,plan})
  t.after(()=>unlink(file))
  assert.equal((await client.callTool({name:'drawio_create',arguments:{name,digest,plan}})).isError,true)
  assert.equal((await call('drawio_verify',{name})).verified,true)
  assert.equal((await call('locate',{name,id:'input'})).sheet,'01_Power.SchDoc')
  const {choices}=await call('locate',{name,id:'rail'})
  assert.equal(choices.length,2)
  assert.equal((await call('locate',{name,id:'rail',sheet:choices[1].sheet})).simulated,true)
  assert.equal((await call('clear_highlight')).cleared,true)
})
