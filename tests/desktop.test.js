import {test} from 'node:test'
import {spawnSync} from 'node:child_process'
import {sample} from '../src/bridge.js'
import assert from 'node:assert/strict'
function call(req){
  const p=spawnSync(process.execPath,['src/desktop.js'],{input:JSON.stringify({file:sample,demo:true,...req}),encoding:'utf8'})
  assert.equal(p.status,0,p.stderr)
  return JSON.parse(p.stdout)
}
test('native worker accepts verified diagrams only, chooses sheets and clears without selection',()=>{
  const {verified,revision,mode}=call({action:'open'})
  assert.ok(verified)
  assert.equal(mode,'demo')
  const req={action:'locate',revision,id:'rail'}
  assert.equal(call(req).choices.length,2)
  assert.equal(call({...req,sheet:'02_Core.SchDoc'}).selected,0)
  assert.match(call({...req,sheet:'missing.SchDoc'}).error,/不在映射/)
  assert.match(call({...req,revision:'stale'}).error,/已更改/)
  assert.match(call({action:'open',file:'untrusted.txt'}).error,/drawio/)
  assert.ok(call({action:'clear'}).cleared)
})
