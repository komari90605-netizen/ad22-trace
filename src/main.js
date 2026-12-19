import {McpServer} from '@modelcontextprotocol/sdk/server/mcp.js'
import {StdioServerTransport} from '@modelcontextprotocol/sdk/server/stdio.js'
import {z} from 'zod'
import {Bridge} from './bridge.js'
import {Service} from './service.js'
import {design,identity,name} from './model.js'

const demo=process.argv.includes('--demo')
const service=new Service(new Bridge({demo}))
const server=new McpServer({name:'ad22-trace',version:'1.2.1'})
const fileName=z.string().regex(/^[a-zA-Z0-9_\u4e00-\u9fff-]{1,80}$/)
const tool=(key,description,inputSchema,fn)=>server.registerTool(key,{
  description:(demo?'[SIMULATED] ':'')+description,inputSchema
},async args=>{
  try{return {content:[{type:'text',text:JSON.stringify(await fn(args))}]}}
  catch(e){return {isError:true,content:[{type:'text',text:e.message}]}}
})
tool('project','Read current project inventory and native reader path. No saved cache.',{},
  ()=>service.use(ctx=>({...service.overview(ctx),reader:service.reader})))
tool('read_document','Read an exact listed file. PCB opens the document. Text reads saved UTF-8.',{file:name},
  ({file})=>service.use(ctx=>service.bridge.document(ctx,file)))
tool('connectivity','Read current components, pins and flattened nets. Optional exact sheet scopes digest. Page with offset.',{
  sheet:name.optional(),offset:z.number().int().nonnegative().default(0),limit:z.number().int().min(1).max(200).default(50)
},({sheet,offset,limit})=>service.use(({s})=>{
  const stamp=identity(s,sheet)
  const parts=s.documents.filter(d=>!sheet||d.file===sheet).flatMap(d=>d.components.map(c=>({sheet:d.file,...c})))
  return {...stamp,mode:demo?'demo':'live',modified:s.documents.filter(d=>d.modified).map(d=>d.file),
    total:parts.length,parts:parts.slice(offset,offset+limit)}
}))
tool('drawio_create','Create a validated diagram under output/. Supply connectivity digest for the same scope and a new name without extension.',{
  name:fileName,digest:z.string().length(64),plan:design
},args=>service.create(args))
tool('drawio_verify','Verify an output diagram against AD. Name excludes extension.',{name:fileName},async ({name})=>{
  const {verified,reason,targets,current}=await service.verify(await service.get(name))
  return {verified,reason,targets,current}
})
tool('locate','Highlight in AD without selecting. Reuse verified mappings while AD confirms no changes. Multiple sheets return choices unless sheet is provided.',{
  name:fileName,id:name,sheet:name.optional()
},async ({name,id,sheet})=>service.navigate(await service.get(name),id,sheet))
tool('clear_highlight','Clear Trace dimming on the current schematic.',{},
  ()=>service.bridge.run(()=>service.bridge.clearHighlight()))

await server.connect(new StdioServerTransport())
