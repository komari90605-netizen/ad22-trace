import test from 'node:test'
import assert from 'node:assert/strict'
import {readFile,writeFile,mkdtemp,rm,readdir,rename} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {setTimeout as sleep} from 'node:timers/promises'
import {Bridge,root,wakeKey,wakePanel} from '../src/bridge.js'

async function inbox(t){
  const dir=await mkdtemp(join(tmpdir(),'Trace-wake-'))
  t.after(()=>rm(dir,{force:true,recursive:true}))
  return dir
}
async function respond(dir,id){
  await writeFile(join(dir,'reply'),id+'\r\nCLEARED\r\nEND\r\n')
  await rename(join(dir,'reply'),join(dir,id+'.out'))
}

test('notify once after publishing a complete request, without awaiting helper exit',async t=>{
  const dir=await inbox(t)
  const calls=[]
  const bridge=new Bridge({dir,timeout:3000,wake:async folder=>{
    const request=await readFile(join(folder,'request.txt'),'ascii')
    calls.push(request)
    await respond(folder,request.split('\r\n')[0])
    return new Promise(()=>{})
  }})
  const {ticket,rows}=await bridge.request('CLEAR')
  assert.deepEqual(calls,[ticket+'\r\nCLEAR\r\n'])
  assert.deepEqual(rows,[['CLEARED']])
  assert.deepEqual(await readdir(dir),[])
})

test('a legacy timer reply can still complete an outstanding request',async t=>{
  const dir=await inbox(t)
  let calls=0
  const bridge=new Bridge({dir,timeout:4000,wake:()=>{calls++;throw Error('notification unavailable')}})
  const pending=bridge.request('CLEAR')
  for(let i=0;i<100 && !calls;i++)await sleep(10)
  const id=(await readFile(join(dir,'request.txt'),'ascii')).split('\r\n')[0]
  await sleep(100)
  await respond(dir,id)
  assert.equal((await pending).ticket,id)
  assert.equal(calls,1)
  assert.deepEqual(await readdir(dir),[])
})

test('only a matching startup marker launches the fixed helper',{skip:process.platform!=='win32'},async t=>{
  const dir=await inbox(t)
  const calls=[]
  for(const marker of ['legacy','TraceWake-'+wakeKey(join(dir,'old')),'TraceWake-'+wakeKey(dir)]){
    await writeFile(join(dir,'started.txt'),'date\r\n'+marker+'\r\n')
    await wakePanel(dir,(...args)=>{calls.push(args);args.at(-1)(null)})
  }
  assert.equal(calls.length,1)
  assert.equal(calls[0][0],join(root,'TraceWake.exe'))
  assert.deepEqual(calls[0][1],[wakeKey(dir)])
  assert.equal(calls[0][2].windowsHide,true)
})

test('a missing wake is retried on the same file and ticket, never republished',async t=>{
  const dir=await inbox(t)
  const ids=[]
  const b=new Bridge({dir,timeout:3500,wake:async()=>{
    const id=(await readFile(join(dir,'request.txt'),'ascii')).split('\r\n')[0]
    ids.push(id)
    if(ids.length===1)throw Error('lost click')
    await respond(dir,id)
  }})
  const {ticket}=await b.request('CLEAR')
  assert.deepEqual(ids,[ticket,ticket])
  assert.deepEqual(await readdir(dir),[])
})

test('acknowledgement stops retry while a long operation is still running',async t=>{
  const dir=await inbox(t)
  let calls=0
  const b=new Bridge({dir,timeout:4000,wake:async()=>{
    if(++calls!==1)return
    const id=(await readFile(join(dir,'request.txt'),'ascii')).split('\r\n')[0]
    await writeFile(join(dir,id+'.ack'),id)
    await sleep(650)
    await respond(dir,id)
  }})
  await b.request('CLEAR')
  assert.equal(calls,1)
  assert.deepEqual(await readdir(dir),[])
})

test('a timed out request cancels all future signals and leaves no IPC files',async t=>{
  const dir=await inbox(t)
  let calls=0
  const b=new Bridge({dir,timeout:530,wake:()=>{calls++;return true}})
  await assert.rejects(b.request('PING'),/已唤醒/)
  assert.equal(calls,2)
  await sleep(850)
  assert.equal(calls,2)
  assert.deepEqual(await readdir(dir),[])
})

test('no DelphiScript timer or background loop, only guarded command handling',async()=>{
  const dfm=await readFile(join(root,'bridge','TracePanel.dfm'),'ascii')
  const pas=await readFile(join(root,'bridge','TracePanel.pas.in'),'ascii')
  assert.doesNotMatch(dfm+pas,/TTimer|OnTimer|PollTimer|WatchTicks|ProcessMessages|SetTimer/i)
  assert.match(dfm,/TabStop = False\s+OnClick = WakeButtonClick/)
  assert.match(pas,/Procedure WakeButtonClick[^]*?If Not PanelRunning Then Exit;\s+Inc\(WakeCount\);\s+If TraceBusy Then Exit;/)
  assert.match(pas,/If LastSeen = Key Then Exit;[^]*?\.ack'[^]*?ExecuteTrace\(Req,Lines\);/)
  assert.match(pas,/If \(Req\[1\] = 'FAST'\) Or \(Req\[1\] = 'CHECK'\)[^]*?CheckWatch;[^]*?STALE/)
  assert.match(pas,/Client.ShowDocument\(ViewDoc\);[^]*?CheckWatch;[^]*?STALE/)
  assert.match(pas,/PanelRunning := False;/)
})
