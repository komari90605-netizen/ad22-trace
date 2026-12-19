import {readFile,writeFile,mkdir,rename,unlink,realpath,stat} from 'node:fs/promises'
import {execFile} from 'node:child_process'
import {randomUUID,createHash} from 'node:crypto'
import {setTimeout as sleep} from 'node:timers/promises'
import {fileURLToPath} from 'node:url'
import path from 'node:path'
import {snapshot,check} from './model.js'
import {TextDecoder} from 'node:util'

export const root=fileURLToPath(new URL('../',import.meta.url))
export const sample=path.join(root,'examples','Aurora.drawio')
const encode=s=>s.replace(/[^\x20-\x7d]/g,c=>'~'+c.charCodeAt(0).toString(16).toUpperCase().padStart(4,'0'))
const decode=s=>s.replace(/~([0-9A-F]{4})/g,(_,n)=>String.fromCharCode(parseInt(n,16)))

// Match only this installation. Never use a command or path from started.txt.
export const wakeKey=dir=>createHash('sha256').update(path.resolve(dir).toLowerCase()).digest('hex').slice(0,16)
export async function wakePanel(dir,launch=execFile){
  if(process.platform!=='win32')return false
  const key=wakeKey(dir)
  const marker=await readFile(path.join(dir,'started.txt'),'utf8')
  if(marker.split(/\r?\n/)[1]!=='TraceWake-'+key)return false
  return new Promise(resolve=>{
    launch(path.join(root,'TraceWake.exe'),[key],{windowsHide:true,timeout:1000},error=>resolve(!error))
  })
}

// AD can have request.txt open for a read just as a response arrives.
// Keep ownership until cleanup finishes. Windows may reject unlink during that read.
export async function removeIpcFile(file,remove=unlink){
  for(let attempt=0;;attempt++){
    try{return await remove(file)}
    catch(e){
      if(e.code==='ENOENT')return
      if(!['EBUSY','EPERM','EACCES'].includes(e.code) || attempt>=10)throw e
      await sleep(15*(attempt+1))
    }
  }
}

// Called only after acquiring request.lock. Never replay an abandoned command.
async function recoverRequest(active,busy){
  const info=await stat(active).catch(e=>{if(e.code!=='ENOENT')throw e})
  if(!info)return
  if(!info.isFile() || info.size>1_000_000 || Date.now()-info.mtimeMs<30_000)throw Error(busy)
  const contents=await readFile(active,'utf8')
  if(!/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\r\n(?:PING|SNAPSHOT|PCB|PROBE|HIGHLIGHT|FAST|CHECK|CLEAR)\r\n/.test(contents))throw Error(busy)
  await removeIpcFile(active)
}
function relative(project,file){
  const w=path.win32
  check(w.isAbsolute(file) && w.isAbsolute(project),'请先保存工程及文件')
  return w.relative(w.dirname(project),file).replaceAll('\\','/')
}
export function fromRows(rows){
  const [[tag,project],...items]=rows
  check(tag==='PROJECT','桥接未返回工程')
  let doc,part
  const documents=[]
  for(const [kind,a,b,c,d,x,y] of items){
    if(kind==='DOC'){
      doc={file:relative(project,a),modified:b==='1',components:[],labels:[]}
      documents.push(doc)
      part=null
    }else if(kind==='LABEL')doc.labels.push({net:a,text:b})
    else if(kind==='PART'){
      part={ref:a,uid:b,value:c,symbol:d,pins:[]}
      if(x!=null && y!=null)part.location={x:Number(x),y:Number(y)}
      doc.components.push(part)
    }else if(kind==='PIN') part.pins.push({number:a,name:b,net:c})
    else throw Error('未知的桥接数据')
  }
  return snapshot.parse({project,documents})
}

// FileAge in DelphiScript has coarse resolution. Catch rapid saves and
// atomic replacements even when the editor is clean between timer ticks.
async function versions(files,before){
  try{
    const values=await Promise.all(files.map(async file=>{
      const f=await stat(file,{bigint:true})
      if(!f.isFile() || (before && (f.mtimeNs>=before || f.ctimeNs>=before)))return null
      return [f.dev,f.ino,f.size,f.mtimeNs,f.ctimeNs].join('/')
    }))
    return values.includes(null)?null:values.join('|')
  }catch{return null}
}

// Each response is correlated to a random request. A new process never replays a pending probe.
export class Bridge {
  constructor({demo=false,dir=path.join(root,'bridge','ipc'),timeout=20000,wake=wakePanel}={}){
    this.demo=demo
    this.dir=dir
    this.timeout=timeout
    this.wake=wake
    this.pending=Promise.resolve()
  }
  run(fn){
    const task=this.pending.then(fn)
    this.pending=task.catch(()=>{})
    return task
  }
  async request(command,...args){
    const ticket=randomUUID()
    const f=name=>path.join(this.dir,name)
    await mkdir(this.dir,{recursive:true})
    const tmp=f(ticket+'.tmp'), active=f('request.txt'), response=f(ticket+'.out')
    const deadline=Date.now()+this.timeout
    const lock=f('request.lock')
    const busy='AD 桥接忙，请稍后重试'
    await writeFile(lock,ticket,{flag:'wx'}).catch(e=>{
      if(e.code==='EEXIST')throw Error(busy)
      throw e
    })
    try{
      // Publish complete messages with a same-directory rename. No NTFS hard-link privilege required.
      await recoverRequest(active,busy)
      await writeFile(tmp,[ticket,command,...args.map(encode)].join('\r\n')+'\r\n',{flag:'wx'})
      await rename(tmp,active)
      try{
        // All attempts signal the same atomic publication. No background task
        // survives the request. An ACK suppresses retries during a long capture.
        let attempt=0,next=0,accepted=false,signalled=false
        const delays=[350,900,1800,3500,Infinity]
        while(Date.now()<deadline){
          try{
            const reply=await readFile(response,'utf8')
            const lines=reply.replace(/^\uFEFF/,'').trimEnd().split(/\r?\n/)
            check(lines.shift()===ticket && lines.pop()==='END','桥接应答不完整')
            const rows=lines.map(l=>l.split('\t').map(decode))
            check(rows[0]?.[0]!=='ERROR',rows[0]?.[1]||'AD 脚本失败')
            return {ticket,rows}
          }catch(e){if(e.code!=='ENOENT')throw e}
          if(!accepted && Date.now()>=next){
            accepted=await stat(f(ticket+'.ack')).then(()=>true,e=>{
              if(e.code!=='ENOENT')throw e
              return false
            })
            if(!accepted){
              next=Date.now()+delays[attempt++]
              // A lost click is recoverable. Do not stall response pickup waiting for a helper.
              void Promise.resolve().then(()=>this.wake(this.dir)).then(ok=>{if(ok)signalled=true},()=>{})
            }
          }
          await sleep(20)
        }
        if(accepted || signalled)throw Error('桥接已唤醒但未及时响应，请检查 AD 对话框和工程状态，勿重复启动面板')
        throw Error('AD22 未响应，请检查 TraceWake.exe、面板、安装路径与运行权限')
      }finally{
        try{await removeIpcFile(active)}
        finally{
          try{await removeIpcFile(response)}
          finally{await removeIpcFile(f(ticket+'.ack'))}
        }
      }
    }finally{
      try{await removeIpcFile(tmp)}
      finally{await removeIpcFile(lock)}
    }
  }
  async read(watch=false){
    if(this.demo)return {s:snapshot.parse(JSON.parse(await readFile(path.join(root,'examples/project.json'),'utf8')))}
    const before=BigInt(Date.now())*1000000n
    const {ticket,rows}=await this.request('SNAPSHOT',...(watch?['WATCH']:[]))
    if(!watch || rows.at(-1)?.[0]!=='WATCH')return {s:fromRows(rows),ticket}
    const [,key]=rows.pop()
    const s=fromRows(rows)
    const files=[s.project,...rows.filter(([type,file])=>type==='DOC' && /\.schdoc$/i.test(file))
      .map(([,file])=>file)]
    const version=await versions(files,before)
    return {s,ticket,watch:key && version?{key,files,version}:null}
  }
  async unchanged({watch}){
    return watch && await versions(watch.files)===watch.version
  }
  async current({watch}){
    const {rows}=await this.request('CHECK',watch.key)
    check(['CURRENT','STALE'].includes(rows[0]?.[0]),'AD 未确认工程状态')
    return rows[0][0]==='CURRENT'
  }
  async document({s,ticket},file){
    const d=s.documents.find(d=>d.file===file)
    check(d,'文件不在当前工程清单中')
    if(/\.schdoc$/i.test(file))return d
    if(/\.pcbdoc$/i.test(file)){
      if(this.demo)return {file,components:[{ref:'U2',footprint:'LQFP',xMM:'25',yMM:'32'}],nets:['+3V3','UART_TX','SPI_MOSI','I2C_SDA','VBUS']}
      const {rows}=await this.request('PCB',ticket,path.win32.resolve(path.win32.dirname(s.project),file))
      check(rows[0][0]==='BOARD','未读取到 PCB')
      return {file,components:rows.filter(r=>r[0]==='FOOTPRINT').map(([,ref,footprint,xMM,yMM])=>({ref,footprint,xMM,yMM})),
        arrays:rows.filter(r=>r[0]==='ARRAY').map(([,source,height,width])=>({source,rows:Number(height),columns:Number(width)})),
        nets:rows.filter(r=>r[0]==='NET').map(r=>r[1])}
    }
    check(/\.(txt|csv|md|json|xml|ini|outjob|prjpcb|net|bom)$/i.test(file),'暂不支持该文件的内容读取')
    if(this.demo)return {file,text:'Aurora demo',source:'fixture'}
    const base=await realpath(path.dirname(s.project))
    const target=await realpath(path.resolve(base,file))
    const rel=path.relative(base,target)
    check(!rel.startsWith('..') && !path.isAbsolute(rel) && !rel.includes(':') && path.extname(target).toLowerCase()===path.extname(file).toLowerCase(),'只允许工程目录内的文本')
    const info=await stat(target)
    check(info.isFile()&& info.size<=1024*1024,'仅支持 1 MiB 内的文本')
    return {file,text:new TextDecoder('utf-8',{fatal:true}).decode(await readFile(target)),source:'disk'}
  }
  async probe({s,ticket,watch},target,net){
    if(this.demo)return {simulated:true,...target,net,selected:0}
    const file=path.win32.resolve(path.win32.dirname(s.project),target.sheet)
    const {rows}=await this.request(watch?'FAST':'HIGHLIGHT',watch?.key??ticket,file,net||'',...target.refs.map(r=>'C'+r),...target.labels.map(t=>'N'+t))
    if(watch && rows[0]?.[0]==='STALE')return null
    const [tag,total,labels,selected,dimmed,wires]=rows[0]
    check(tag==='HIGHLIGHTED' && Number(total)>0 && selected==='0','AD 未确认无选中高亮，请重新加载 Trace 脚本')
    return {simulated:false,...target,net,highlighted:Number(total),highlightedLabels:Number(labels),
      highlightedWires:Number(wires??0),dimmed:Number(dimmed??0),selected:0}
  }
  async clearHighlight(){
    if(this.demo)return {simulated:true,cleared:true}
    const {rows}=await this.request('CLEAR')
    check(rows[0][0]==='CLEARED','AD 未确认清除高亮')
    return {simulated:false,cleared:true}
  }
}
