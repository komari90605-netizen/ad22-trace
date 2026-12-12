// One short-lived worker per action. The native reader never opens a socket.
import {readFile,stat} from 'node:fs/promises'
import {createHash} from 'node:crypto'
import {stdin,stdout} from 'node:process'
import {json} from 'node:stream/consumers'
import {Bridge} from './bridge.js'
import {Service} from './service.js'
import {check} from './model.js'

async function handle({demo,action,file,revision,id,sheet}){
  const svc=new Service(new Bridge({demo:demo===true}))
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
try{
  stdout.write(JSON.stringify(await handle(await json(stdin))))
}catch(e){
  stdout.write(JSON.stringify({error:e.message}))
}
