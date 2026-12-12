import path from 'node:path'
import {mkdir,writeFile,readFile,realpath} from 'node:fs/promises'
import {root} from './bridge.js'
import {inspect,identity,check} from './model.js'
import {generate,parse} from './drawio.js'

export class Service{
  constructor(bridge,output=path.join(root,'output')){
    this.bridge=bridge
    this.output=output
    this.reader=path.join(root,'Trace.exe')
  }
  use(fn){
    return this.bridge.run(async()=>fn(await this.bridge.read()))
  }
  // Keep one verified mapping in this client process. Only the live panel
  // can authorize reuse of its ticket, including after a sheet picker.
  async validate(xml,{plan,stamp},result){
    this.mapping=null
    const ctx=await this.bridge.read(true)
    if(result)result.current=this.overview(ctx)
    let targets
    try{targets=inspect(ctx.s,plan,stamp).targets}
    catch(e){e.code='MAPPING_INVALID';throw e}
    return {xml,ctx,targets,plan}
  }
  overview({s}){
    return {mode:this.bridge.demo?'demo':'live',project:s.project,documents:s.documents.map(d=>({file:d.file,modified:d.modified,components:d.components.length})),
      digest:s.documents.some(d=>/\.schdoc$/i.test(d.file))?identity(s).digest:null}
  }
  async create(input){
    return this.use(async ctx=>{
      const {s}=ctx
      check(identity(s,input.plan.sheet).digest===input.digest,'读取设计后工程已更新，请重新读取')
      const xml=await generate(s,input.plan)
      const diagram=parse(xml)
      inspect(s,diagram.plan,diagram.stamp)
      await mkdir(this.output,{recursive:true})
      const file=path.join(this.output,input.name+'.drawio')
      await writeFile(file,xml,{flag:'wx'})
      return {file,verified:true,mode:this.overview(ctx).mode,reader:this.reader}
    })
  }
  async get(name){
    check(/^[a-zA-Z0-9_\u4e00-\u9fff-]{1,80}$/.test(name),'文件名无效')
    const file=await realpath(path.join(this.output,name+'.drawio'))
    check(path.dirname(file)===await realpath(this.output),'文件超出输出目录')
    return readFile(file,'utf8')
  }
  async verify(xml){
    const d=parse(xml)
    const result={...d,mode:this.bridge.demo?'demo':'live',verified:false}
    try{
      await this.bridge.run(async()=>{
        const mapping=await this.validate(xml,d,result)
        if(mapping.ctx.watch)this.mapping=mapping
        result.targets=mapping.targets
        result.verified=true
      })
    }catch(e){
      result.reason=e.message
      // No snapshot means we could not compare the design at all.
      result.retryable=!result.current
    }
    return result
  }
  async locate({ctx,targets,plan},id,sheet,reused){
    check(Object.hasOwn(targets,id),'无此映射')
    const choices=targets[id]
    if(!sheet && choices.length>1){
      if(reused && !await this.bridge.current(ctx))return null
      return {choices}
    }
    const target=sheet?choices.find(t=>t.sheet===sheet):choices[0]
    check(target,'所选原理图不在映射内')
    return this.bridge.probe(ctx,target,plan.links.find(e=>e.id===id)?.net)
  }
  async navigate(xml,id,sheet){
    return this.bridge.run(async()=>{
      const cached=this.mapping
      this.mapping=null
      if(cached?.xml===xml && await this.bridge.unchanged(cached.ctx)){
        const hit=await this.locate(cached,id,sheet,true)
        if(hit){
          this.mapping=cached
          return hit
        }
        // Only STALE guarantees that no highlight was applied. Never retry
        // after an IPC failure or an ambiguous response.
      }
      const fresh=await this.validate(xml,parse(xml))
      const result=await this.locate(fresh,id,sheet,false)
      check(result,'定位期间工程已更改，请重试')
      if(fresh.ctx.watch)this.mapping=fresh
      return result
    })
  }
}
