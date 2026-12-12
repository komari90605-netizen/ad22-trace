import {createHash} from 'node:crypto'
import {win32 as path} from 'node:path'
import {z} from 'zod'

export const name = z.string().min(1).max(1024).regex(/^[^\x00-\x1f]+$/)
const part = z.object({ref:name, uid:name, value:z.string(), symbol:z.string(),
  location:z.object({x:z.number().finite(),y:z.number().finite()}).optional(),
  pins:z.array(z.object({number:name, name:z.string(), net:z.string()}))})
export const snapshot = z.object({
  project:name,
  documents:z.array(z.object({file:name, modified:z.boolean().default(false),
    labels:z.array(z.object({net:name,text:name})).default([]),components:z.array(part).default([])}))
})
export const binding = z.object({sheet:name, ref:name}).strict()
const id = z.string().regex(/^[a-zA-Z][a-zA-Z0-9_-]{0,63}$/)
export const design = z.object({
  title:name.max(80), sheet:name.optional(),
  modules:z.array(z.object({id,label:name.max(60),parts:z.array(binding).min(1).max(500),
    kind:z.enum(['power','control','io','analog','memory','other']).default('other')}).strict()).min(1).max(250),
  links:z.array(z.object({id,from:id,to:id,net:name,label:name.max(60).optional(),
    direction:z.enum(['forward','both','none']).default('forward')}).strict()).max(500)
}).strict()

export function check(ok, message) {if(!ok) throw new Error(message)}
export function sheets(s, sheet){
  const docs=s.documents.filter(d=>/\.SchDoc$/i.test(d.file) && (!sheet || sheet===d.file))
  check(docs.length,'当前工程中找不到对应的原理图')
  check(new Set(docs.map(d=>d.file.toLowerCase())).size===docs.length,'原理图路径重复')
  return docs
}
const stable = arr=>arr.map(x=>JSON.stringify(x)).sort()
export function identity(s, sheet) {
  const docs=sheets(s,sheet)
  const rows=docs.map(d=>[d.file,stable(d.labels),stable(d.components.map(c=>
    [c.ref,c.uid,c.value,c.symbol,stable(c.pins.map(p=>[p.number,p.name,p.net]))]))])
  return {version:'1',project:path.basename(s.project),sheet:sheet||'',
    digest:createHash('sha256').update(JSON.stringify([path.normalize(s.project).toLowerCase(),stable(rows)])).digest('hex')}
}

export function inspect(s, plan, stamp) {
  const actual=identity(s,plan.sheet)
  if(stamp){
    check(stamp.project===actual.project,'工程名称不同，图纸属于 '+stamp.project)
    check(stamp.digest===actual.digest,'工程路径、图纸、器件或引脚连接已变化，请重新生成框图')
  }
  const modules=new Map(), nets=new Map(), ids=new Set()
  const index=new Map(), aliases=new Map()
  function netRefs(net,file){
    if(!nets.has(net)) nets.set(net,new Map())
    const bySheet=nets.get(net)
    if(!bySheet.has(file)) bySheet.set(file,new Set())
    return bySheet.get(file)
  }
  // A sheet digest limits module bindings. Shared nets can still be followed
  // to other pages in the freshly compiled project.
  const usedNets=new Set(plan.links.map(e=>e.net))
  for(const doc of sheets(s)){
    const inScope=!plan.sheet || doc.file===plan.sheet
    const relevant=inScope || doc.labels.some(l=>usedNets.has(l.net)) ||
      doc.components.some(c=>c.pins.some(p=>usedNets.has(p.net)))
    if(!relevant)continue
    check(!doc.modified,'请先保存并编译已修改的原理图 '+doc.file)
    const refs=new Map()
    if(inScope)index.set(doc.file,refs)
    const labels=new Map()
    aliases.set(doc.file,labels)
    for(const {net,text} of doc.labels){
      netRefs(net,doc.file)
      if(!labels.has(net))labels.set(net,new Set())
      labels.get(net).add(text)
    }
    for(const c of doc.components){
      if(!refs.has(c.ref)) refs.set(c.ref,new Set())
      for(const {net} of c.pins) if(net){
        refs.get(c.ref).add(net)
        netRefs(net,doc.file).add(c.ref)
      }
    }
  }
  const routes=new Map()
  for(const m of [...plan.modules,...plan.links]){
    check(!ids.has(m.id),'重复 ID '+m.id)
    ids.add(m.id)
    if(m.parts){
      const connected=new Set(), targets=new Map()
      for(const {sheet,ref} of m.parts){
        const wires=index.get(sheet)?.get(ref)
        check(wires && !ref.includes('?'),'器件不存在或位号未确定 '+sheet+' / '+ref)
        wires.forEach(n=>connected.add(n))
        if(!targets.has(sheet)) targets.set(sheet,new Set())
        targets.get(sheet).add(ref)
      }
      modules.set(m.id,connected)
      routes.set(m.id,targets)
    }else{
      check(m.from!==m.to && modules.get(m.from)?.has(m.net) && modules.get(m.to)?.has(m.net),
        '网络无法连接指定的两个模块 '+m.id+' / '+m.net)
      routes.set(m.id,nets.get(m.net))
    }
  }
  const linkNet=new Map(plan.links.map(e=>[e.id,e.net]))
  return {stamp:actual,targets:Object.fromEntries([...routes].map(([id,targets])=>
    [id,[...targets].map(([sheet,refs])=>({sheet,refs:[...refs].sort(),
      labels:[...(aliases.get(sheet).get(linkNet.get(id))||[])].sort()}))]))}
}
