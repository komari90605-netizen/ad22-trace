// One private stdin/stdout pipe per reader. EOF releases the in-memory mapping.
import {readFile,stat} from 'node:fs/promises'
import {createHash} from 'node:crypto'
import {stdin,stdout} from 'node:process'
import {createInterface} from 'node:readline'
import {Bridge} from './bridge.js'
import {Service} from './service.js'
import {check} from './model.js'

async function handle(svc,{action,file,revision,id,sheet}){
  if(action==='clear')return svc.bridge.clearHighlight()
  check(typeof file==='string' && /\.drawio$/i.test(file),'请选择 .drawio 文件')
  const info=await stat(file)
  check(info.isFile() && info.size<=5_000_000,'只支持不超过 5 MB 的文件')
  const xml=await readFile(file,'utf8')
  const hash=createHash('sha256').update(xml).digest('hex')
  if(action==='open')return {...await svc.verify(xml),revision:hash}
  check(action==='locate' && revision===hash,'框图已更改，请重新验证')
  return svc.navigate(xml,id,sheet || undefined)
}
let svc
for await(const line of createInterface({input:stdin,crlfDelay:Infinity})){
  try{
    const request=JSON.parse(line)
    const demo=request.demo===true
    if(svc?.bridge.demo!==demo)svc=new Service(new Bridge({demo}))
    stdout.write(JSON.stringify(await handle(svc,request))+'\n')
  }catch(e){
    stdout.write(JSON.stringify({error:e.message})+'\n')
  }
}
