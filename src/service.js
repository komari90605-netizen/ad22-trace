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
      await this.use(ctx=>{
        result.current=this.overview(ctx)
        result.targets=inspect(ctx.s,d.plan,d.stamp).targets
        result.verified=true
      })
    }catch(e){
      result.reason=e.message
      // No snapshot means we could not compare the design at all.
      result.retryable=!result.current
    }
    return result
  }
  async navigate(xml,id,sheet){
    const {plan,stamp}=parse(xml)
    return this.use(async ctx=>{
      let routes
      try{routes=inspect(ctx.s,plan,stamp).targets}
      catch(e){e.code='MAPPING_INVALID';throw e}
      check(Object.hasOwn(routes,id),'无此映射')
      const choices=routes[id]
      if(!sheet && choices.length>1)return {choices}
      const target=sheet?choices.find(t=>t.sheet===sheet):choices[0]
      check(target,'所选原理图不在映射内')
      return this.bridge.probe(ctx,target,plan.links.find(e=>e.id===id)?.net)
    })
  }
}
