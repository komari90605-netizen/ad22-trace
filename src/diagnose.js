import {execFile} from 'node:child_process'
import {promisify} from 'node:util'
import {readFile,writeFile} from 'node:fs/promises'
import {join} from 'node:path'
import {setTimeout as sleep} from 'node:timers/promises'
import {Bridge,root,wakeKey} from './bridge.js'

const bridge=new Bridge({timeout:12000})
const marker=join(bridge.dir,'started.txt')
const report=join(bridge.dir,'diagnostic.json')
const key=wakeKey(bridge.dir)
const result={started:new Date(),samples:[]}
const save=()=>writeFile(report,JSON.stringify(result,null,2))
async function ping(){
  const {rows}=await bridge.request('PING')
  if(rows[0]?.[0]!=='EVENT' || !/^\d+$/.test(rows[0][1]))throw Error('请关闭旧面板并重新加载新版 StartTrace。')
  return Number(rows[0][1])
}
async function sample(){
  const {stdout}=await promisify(execFile)(join(root,'TraceWake.exe'),[key,'--memory'],{windowsHide:true,timeout:3000})
  const [pid,bytes]=stdout.trim().split(' ').map(Number)
  if(!pid||!bytes||result.pid && pid!==result.pid)throw Error('AD 进程发生变化或无法读取私有内存。')
  result.pid=pid
  result.samples.push({at:Date.now(),bytes})
  await save()
}
async function run(){
  const session=await readFile(marker,'utf8').catch(()=>null)
  if(!session?.includes('EVENT-1') || !session.includes('TraceWake-'+key))throw Error('请先在 AD 中运行同一目录下的新版 StartTrace。')
  await save()
  result.first=await ping()
  const {s,watch}=await bridge.read(true)
  result.documents=s.documents.length
  result.watch=!!watch
  if(watch && !await bridge.current({watch}))throw Error('工程状态已变化，请在工程稳定时重试。')
  if(await bridge.current({watch:{key:'invalid'}}))throw Error('无效的工程标识未被拒绝。')
  result.before=await ping()
  await sample()
  for(let i=1;i<=24;i++){
    await sleep(result.samples[0].at+i*5000-Date.now())
    await sample()
  }
  result.after=await ping()
  if(await readFile(marker,'utf8')!==session)throw Error('自检期间面板已重启，请重试。')
  result.extra=result.after-result.before-1
  result.elapsedMs=result.samples.at(-1).at-result.samples[0].at
  result.deltaMiB=(result.samples.at(-1).bytes-result.samples[0].bytes)/1048576
  result.current=watch?await bridge.current({watch}):null
  result.finished=new Date()
  await save()
  console.log(['自检结束，详情见 bridge\\ipc\\diagnostic.json。',
    '空闲时段额外唤醒次数 '+result.extra,
    'AD 私有内存变化 '+result.deltaMiB.toFixed(2)+' MiB',
    '读取文档数 '+result.documents,
    '内存数据包含整个 AD 进程的活动。'].join('\n'))
}
run().catch(async e=>{
  result.error=e.message
  await save().catch(()=>{})
  console.error(e.message)
  process.exitCode=1
})
