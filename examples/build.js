import {generate} from '../src/drawio.js'
import {snapshot} from '../src/model.js'
import {writeFile} from 'node:fs/promises'
import project from './project.json' with {type:'json'}
import design from './diagram.json' with {type:'json'}
await writeFile(new URL('Aurora.drawio',import.meta.url),await generate(snapshot.parse(project),design))
