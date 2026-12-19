import {mkdir,readFile,writeFile} from 'node:fs/promises'
import path from 'node:path'
import {root,wakeKey} from './bridge.js'
import './service.js'
import '@modelcontextprotocol/sdk/server/mcp.js'
import 'elkjs/lib/elk.bundled.js'

const file=(...parts)=>path.join(root,...parts)
if (/[^\x20-\x7e]|['|]/.test(root))throw Error('Use a writable ASCII folder without apostrophes or pipes for the AD22 script, e.g. D:\\Trace')
const inbox=file('bridge','ipc')
for(const dir of [inbox,file('output')])await mkdir(dir,{recursive:true})
const template=(await readFile(file('bridge','TracePanel.pas.in'),'ascii')).replace('@WAKE@',wakeKey(inbox))
if(!template.includes('@INBOX@'))throw Error('Incomplete TracePanel.pas.in')
const dest=file('bridge','TracePanel.pas')
const body=template.replace('@INBOX@',()=>inbox+'\\')
let existing
try{existing=await readFile(dest,'ascii')}catch(e){if(e.code!=='ENOENT')throw e}
if(existing!==body)await writeFile(dest,body,'ascii')
const settings={command:process.execPath,args:[file('src','main.js')]}
await writeFile(file('mcp-config.json'),JSON.stringify({mcpServers:{'ad22-trace':settings}},null,2)+'\n')
console.log('Trace ready. Merge mcp-config.json into your MCP client.')
