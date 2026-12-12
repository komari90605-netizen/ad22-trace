import {DOMParser} from '@xmldom/xmldom'
import {inflateRawSync} from 'node:zlib'
import {design,inspect,check} from './model.js'

const palette={power:'#b76b12',io:'#2563af',control:'#08796c',analog:'#9260b4',memory:'#5263ba',other:'#475569'}
function escape(s){return String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;').replaceAll('\n','&#10;')}
const attrs=o=>Object.entries(o).map(([k,v])=>k+'="'+escape(v)+'"').join(' ')
const width=s=>Array.from(s).reduce((w,c)=>w+(c.charCodeAt(0)>255?17:10),0)
let elk
export async function generate(s,input){
  const plan=design.parse(input)
  const {stamp}=inspect(s,plan)
  elk??=new (await import('elkjs/lib/elk.bundled.js')).default()
  const g=await elk.layout({id:'0',layoutOptions:{
    'elk.algorithm':'layered','elk.direction':'RIGHT','elk.edgeRouting':'ORTHOGONAL',
    'elk.layered.nodePlacement.strategy':'NETWORK_SIMPLEX',
    'elk.spacing.nodeNode':plan.modules.length>10?'28':'74','elk.layered.spacing.nodeNodeBetweenLayers':'30',
    'elk.spacing.edgeNode':'26','elk.padding':'[top=42,left=42,bottom=42,right=42]'
  },children:plan.modules.map(m=>({id:m.id,width:Math.max(184,width(m.label)+90),height:98})),
  edges:plan.links.map(e=>({id:e.id,sources:[e.from],targets:[e.to],
    labels:[{text:e.label||e.net,width:width(e.label||e.net)+12,height:24}]}))})
  const trace=JSON.stringify(stamp)
  let xml=`<mxfile host="Trace"><diagram id="logic" name="${escape(plan.title)}">
<mxGraphModel grid="1" page="0"><root><mxCell id="0"/><mxCell id="1" parent="0"/>
`
  for(const m of plan.modules){
    const {x,y,width,height}=g.children.find(n=>n.id===m.id)
    const refs=m.parts.map(p=>p.ref)
    const label=m.label+'\n'+refs.slice(0,3).join(' · ')+(refs.length>3?' …':'')
    xml+=`<object ${attrs({id:m.id,label,trace,parts:JSON.stringify(m.parts),kind:m.kind})}>
<mxCell vertex="1" parent="1" style="rounded=1;arcSize=12;whiteSpace=wrap;html=0;fontSize=15;fontStyle=1;fillColor=#ffffff;strokeWidth=2;strokeColor=${palette[m.kind]};fontColor=#183244;">
<mxGeometry ${attrs({x,y,width,height})} as="geometry"/></mxCell></object>
`
  }
  for(const e of plan.links){
    const edge=g.edges.find(n=>n.id===e.id)
    const {startPoint:a,endPoint:b,bendPoints=[]}=edge.sections[0]
    const anchor=(p,id,key)=>{
      const n=g.children.find(n=>n.id===id)
      return key+'X='+((p.x-n.x)/n.width)+';'+key+'Y='+((p.y-n.y)/n.height)+';'
    }
    const style=anchor(a,e.from,'exit')+anchor(b,e.to,'entry')
    const points=bendPoints.map(({x,y})=>'<mxPoint '+attrs({x,y})+'/>').join('')
    xml+=`<object ${attrs({id:e.id,label:e.label||e.net,trace,net:e.net})}>
<mxCell edge="1" source="${e.from}" target="${e.to}" parent="1" style="${style}rounded=1;strokeWidth=2;strokeColor=#56758a;labelBackgroundColor=#ffffff;fontColor=#345167;fontSize=13;startArrow=${e.direction==='both'?'block':'none'};endArrow=${e.direction==='none'?'none':'block'};">
<mxGeometry relative="1" as="geometry"><Array as="points">${points}</Array></mxGeometry></mxCell></object>
`
  }
  return xml+'</root></mxGraphModel></diagram></mxfile>'
}

function parseXML(xml){
  check(xml.length<=5_000_000 && !/<!DOCTYPE|<!ENTITY/i.test(xml),'文件太大或含外部声明')
  return new DOMParser({onError:()=>{throw Error('XML 格式错误')}}).parseFromString(xml,'application/xml').documentElement
}
function number(n,positive=false){
  const v=Number(n)
  check(n!=null && Number.isFinite(v) && Math.abs(v)<1e6 && (!positive || v>0),'无效的图形坐标')
  return v
}
export function parse(xml){
  const file=parseXML(xml)
  const pages=file.getElementsByTagName('diagram')
  check(file.tagName==='mxfile' && pages.length===1,'目前支持一页带 Trace 映射的 .drawio 文件')
  const page=pages[0]
  let model=page.getElementsByTagName('mxGraphModel')[0]
  if(!model){
    const bytes=inflateRawSync(Buffer.from(page.textContent.trim(),'base64'),{maxOutputLength:5_000_000})
    model=parseXML(decodeURIComponent(bytes.toString()))
  }
  const root=model.getElementsByTagName('root')[0]
  check(model.tagName==='mxGraphModel' && root,'缺少 mxGraphModel')
  const plan={title:page.getAttribute('name')||'逻辑框图',modules:[],links:[]}
  const geometry=new Map(), lines=[]
  let trace
  for(const obj of Array.from(root.childNodes)){
    if(obj.nodeType!==1) continue
    if(obj.tagName==='mxCell' && ['0','1'].includes(obj.getAttribute('id')) && !obj.hasAttribute('vertex') && !obj.hasAttribute('edge'))continue
    const attr=k=>obj.getAttribute(k)
    check(['object','UserObject'].includes(obj.tagName) && attr('trace'),'存在未绑定的图形，请使用配套 skill 生成')
    trace??=attr('trace')
    check(trace===attr('trace'),'图形来自不同的工程版本')
    const cells=obj.getElementsByTagName('mxCell')
    const c=cells[0], id=attr('id')
    check(cells.length===1 && c.getAttribute('parent')==='1','不支持嵌套分组或多图层')
    const geo=c.getElementsByTagName('mxGeometry')[0]
    check(geo,'图形缺少几何信息')
    const style=Object.fromEntries((c.getAttribute('style')||'').split(';').map(s=>s.split('=')))
    if(c.getAttribute('vertex')==='1'){
      plan.modules.push({id,kind:attr('kind'),label:attr('label')?.split('\n')[0],parts:JSON.parse(attr('parts'))})
      const rect={x:number(geo.getAttribute('x')||0),y:number(geo.getAttribute('y')||0),
        width:number(geo.getAttribute('width'),true),height:number(geo.getAttribute('height'),true)}
      geometry.set(id,rect)
    }else{
      check(c.getAttribute('edge')==='1','未知的图形类型')
      const e={id,net:attr('net'),label:attr('label'),from:c.getAttribute('source'),to:c.getAttribute('target'),
        direction:style.endArrow==='none'?'none':style.startArrow && style.startArrow!=='none'?'both':'forward'}
      plan.links.push(e)
      const arr=geo.getElementsByTagName('Array')[0]
      const via=arr?Array.from(arr.getElementsByTagName('mxPoint'),p=>({x:number(p.getAttribute('x')||0),y:number(p.getAttribute('y')||0)})):[]
      lines.push({e,style,via})
    }
  }
  check(trace,'无工程映射')
  const stamp=JSON.parse(trace)
  check(stamp.version==='1' && typeof stamp.project==='string' && /^[0-9a-f]{64}$/.test(stamp.digest),'映射版本或指纹无效')
  if(stamp.sheet) plan.sheet=stamp.sheet
  const clean=design.parse(plan)
  check(new Set([...clean.modules,...clean.links].map(m=>m.id)).size===clean.modules.length+clean.links.length,'重复的图形 ID')
  for(const {e,style,via} of lines){
    function anchor(id,key){
      const n=geometry.get(id)
      check(n,'连线缺少端点')
      return {x:n.x+n.width*number(style[key+'X']??(key==='exit'?1:0)),y:n.y+n.height*number(style[key+'Y']??0.5)}
    }
    geometry.set(e.id,{points:[anchor(e.from,'exit'),...via,anchor(e.to,'entry')]})
  }
  return {plan:clean,stamp,geometry:Object.fromEntries(geometry)}
}
