import test from 'node:test'
import assert from 'node:assert/strict'
import {deflateRawSync} from 'node:zlib'
import {readFile,mkdtemp,writeFile,rename,rm,access,utimes,readdir} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {setTimeout as sleep} from 'node:timers/promises'
import {snapshot,identity,inspect,design} from '../src/model.js'
import {generate,parse} from '../src/drawio.js'
import {Service} from '../src/service.js'
import {Bridge,sample,removeIpcFile} from '../src/bridge.js'
import project from '../examples/project.json' with {type:'json'}
import input from '../examples/diagram.json' with {type:'json'}

const xml=await readFile(sample,'utf8')
const s=snapshot.parse(project)
const plan=design.parse(input)
const {stamp}=parse(xml)
const demo=()=>new Service(new Bridge({demo:true}))
async function temp(t){
  const dir=await mkdtemp(join(tmpdir(),'trace-'))
  t.after(()=>rm(dir,{recursive:true,force:true}))
  return dir
}

test('generated sample round trips, including raw-deflate draw.io pages',async()=>{
  assert.equal(await generate(s,input),xml)
  const packed=xml.replace(/<mxGraphModel[\s\S]+<\/mxGraphModel>/,str=>deflateRawSync(encodeURIComponent(str)).toString('base64'))
  const d=parse(packed)
  assert.deepEqual(d,parse(xml))
  assert.equal(inspect(s,d.plan,d.stamp).targets.rail.length,2)
  assert.equal((await demo().verify(xml.replaceAll('<object ','<UserObject ').replaceAll('</object>','</UserObject>'))).verified,true)
})
test('ordering is irrelevant while changed pins, paths, dirty sheets and missing bindings block navigation',async()=>{
  const changed=structuredClone(s)
  changed.documents.reverse()
  assert.deepEqual(identity(changed),stamp)
  changed.documents.find(d=>d.file==='02_Core.SchDoc').components[0].pins[0].number='99'
  assert.throws(()=>inspect(changed,plan,stamp),/已变化/)
  assert.throws(()=>inspect({...s,project:'E:\\Aurora.PrjPcb'},plan,stamp),/已变化/)
  const dirty=structuredClone(s)
  dirty.documents[0].modified=true
  assert.throws(()=>inspect(dirty,plan,stamp),/保存/)
  assert.throws(()=>inspect(s,{...plan,links:[{...plan.links[0],net:'UART_TX'}]},stamp),/无法连接/)
  const svc=demo()
  await assert.rejects(svc.navigate(xml.replace('J1&quot;','J9&quot;'),'usb'),/器件不存在/)
  await assert.rejects(svc.navigate(xml,'rail','03_Interface.SchDoc'),/不在映射/)
  await assert.rejects(svc.navigate(xml,'constructor'),/无此映射/)
})
test('sheet scope ignores unrelated edits and rejects references outside scope',async()=>{
  const sheet='01_Power.SchDoc'
  const d=parse(await generate(s,{...input,sheet,modules:input.modules.slice(0,2),links:input.links.slice(0,1)}))
  const other=structuredClone(s)
  other.documents[1].components=[]
  assert.equal(inspect(other,d.plan,d.stamp).targets.input.length,1)
  other.documents[1].labels.push({text:'USB_V',net:'VBUS'})
  assert.equal(inspect(other,d.plan,d.stamp).targets.input.length,2)
  await assert.rejects(generate(s,{...input,sheet}),/器件不存在/)
})
test('aliases on a port-only sheet, XML escaping and multi-sheet module choices',async()=>{
  const changed=structuredClone(s)
  changed.documents[2].labels.push({net:'+3V3',text:'VCC'})
  const p=structuredClone(plan)
  p.modules[0].label='插座 <&"'
  p.modules[0].parts.push({ref:'U2',sheet:'02_Core.SchDoc'})
  const d=parse(await generate(changed,p))
  const {targets}=inspect(changed,d.plan,d.stamp)
  assert.equal(d.plan.modules[0].label,p.modules[0].label)
  assert.equal(targets.usb.length,2)
  assert.deepEqual(targets.rail[2],{sheet:'03_Interface.SchDoc',refs:[],labels:['VCC']})
})
test('reject unsupported or malformed input',()=>{
  for(const text of ['<!DOCTYPE a>'+xml,xml.replace('id="ldo"','id="usb"'),'<mxfile/>',xml.replace('vertex="1"','vertex="0"'),xml.replace('<object ','<other ')])
    assert.throws(()=>parse(text))
})
test('fresh verification for each navigation, even after a sheet picker',async()=>{
  const svc=demo()
  assert.equal((await svc.verify(xml)).verified,true)
  assert.equal((await svc.navigate(xml,'rail')).choices.length,2)
  svc.bridge.read=async()=>({s:{...s,project:'E:\\Aurora.PrjPcb'}})
  await assert.rejects(svc.navigate(xml,'rail','01_Power.SchDoc'),/已变化/)
})
test('IPC ticket correlation and encoded non-ASCII, serialized calls, no replay on timeout',async t=>{
  const dir=await temp(t)
  const bridge=new Bridge({dir,timeout:1800})
  const active=join(dir,'request.txt')
  const work=bridge.run(async()=>{
    const ctx=await bridge.read()
    assert.equal(ctx.s.documents[0].file,'电.SchDoc')
    return bridge.probe(ctx,{sheet:'电.SchDoc',refs:['U1'],labels:['电']},'VCC')
  })
  let first
  for(let i=0;i<2;i++){
    let req
    for(let j=0;j<120;j++){
      req=(await readFile(active,'utf8').catch(()=>'' )).split('\r\n')
      if(req[0]&&req[0]!==first)break
      await sleep(10)
    }
    const id=req[0]
    assert.equal(req[1],i?'HIGHLIGHT':'SNAPSHOT')
    if(!i)first=id
    else assert.deepEqual(req.slice(2,7),[first,'D:\\~7535.SchDoc','VCC','CU1','N~7535'])
    const payload=i?'HIGHLIGHTED\t3\t1\t0\t40\t1':'PROJECT\tD:\\A.PrjPcb\r\nDOC\tD:\\~7535.SchDoc\t0\r\nPART\tU1\tAA\tIC\tIC\r\nPIN\t1\tV\tVCC\r\nLABEL\tVCC\t~7535'
    await writeFile(join(dir,'tmp'),id+'\r\n'+payload+'\r\nEND\r\n')
    await rename(join(dir,'tmp'),join(dir,id+'.out'))
  }
  const r=await work
  assert.equal(r.highlighted,3)
  assert.equal(r.highlightedWires,1)
  assert.equal(r.highlightedLabels,1)
  assert.equal(r.dimmed,40)
  assert.equal(r.selected,0)
  bridge.timeout=50
  await assert.rejects(bridge.read(),/未响应/)
  await assert.rejects(access(active))
})
test('reject selection-only scripts and any highlight with nonzero selection',async()=>{
  const b=new Bridge()
  for(const row of [['SELECTED','3'],['HIGHLIGHTED','3','1','2','40','1']]){
    b.request=async()=>({rows:[row]})
    await assert.rejects(b.probe({s,ticket:'t'},{sheet:'01_Power.SchDoc',refs:['U1'],labels:[]}),/无选中/)
  }
})
test('IPC will not replace another pending request or its lock',async t=>{
  const dir=await temp(t)
  const bridge=new Bridge({dir,timeout:50})
  const active=join(dir,'request.txt'),lock=join(dir,'request.lock')
  await writeFile(active,'pending')
  await assert.rejects(bridge.read(),/桥接忙/)
  assert.equal(await readFile(active,'utf8'),'pending')
  await writeFile(lock,'owner')
  await assert.rejects(bridge.read(),/桥接忙/)
  assert.equal(await readFile(lock,'utf8'),'owner')
})
test('Windows sharing errors retry cleanup, unexpected failures stay visible',async()=>{
  let attempts=0
  await removeIpcFile('request.txt',async()=>{
    const code=['EPERM','EBUSY','EACCES'][attempts++]
    if(code)throw Object.assign(Error('in use'),{code})
  })
  assert.equal(attempts,4)
  await assert.rejects(removeIpcFile('request.txt',async()=>{throw Error('failure')}),/failure/)
})
test('abandoned snapshots recover automatically while recent or unknown files are protected',async t=>{
  const dir=await temp(t)
  const b=new Bridge({dir,timeout:60})
  const file=join(dir,'request.txt')
  const request='302a683e-03d1-4eaa-821a-f6fd8173d40f\r\nSNAPSHOT\r\n'
  await writeFile(file,request)
  await assert.rejects(b.read(),/桥接忙/)
  assert.equal(await readFile(file,'utf8'),request)
  const old=new Date(Date.now()-120000)
  await utimes(file,old,old)
  await assert.rejects(b.read(),/未响应/)
  assert.deepEqual(await readdir(dir),[])
  await writeFile(file,'other data')
  await utimes(file,old,old)
  await assert.rejects(b.read(),/桥接忙/)
  assert.equal(await readFile(file,'utf8'),'other data')
})
test('AD22 component coordinates do not invalidate diagram, board panel arrays are preserved',async()=>{
  const moved=structuredClone(s)
  moved.documents[0].components[0].location={x:500000,y:1500000}
  assert.deepEqual(identity(snapshot.parse(moved)),stamp)
  const b=new Bridge()
  b.request=async()=>({rows:[['BOARD','Aurora.PcbDoc'],['ARRAY','Source.PcbDoc','2','3']]})
  const board=await b.document({s,ticket:'t'},'Aurora.PcbDoc')
  assert.deepEqual(board.arrays,[{source:'Source.PcbDoc',rows:2,columns:3}])
})
