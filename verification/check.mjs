#!/usr/bin/env node
import { mkdirSync, writeFileSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { environment } from './doctor.mjs'
import { repo,tools } from './target.mjs'
const directory=join(repo,'artifacts','verification','checks-'+Date.now()+'-'+randomUUID().slice(0,8))
mkdirSync(directory,{recursive:true})
const env=environment()
writeFileSync(join(directory,'environment.json'),JSON.stringify(env,null,2)+'\n')
const tests=spawnSync(process.execPath,['--test','--test-reporter=spec','gate.test.mjs','verification.test.mjs'],{
 cwd:tools,encoding:'utf8',windowsHide:true,timeout:60000
})
const log=[tests.stdout,tests.stderr,tests.error?.message].filter(Boolean).join('\n')
writeFileSync(join(directory,'checks.txt'),log)
const result={scope:'verification-environment',status:env.status==='ENV_READY'&&tests.status===0?'passed':'failed',
 toolStatus:env.status,missing:env.missing,testsExitCode:tests.status,desktop:env.desktop.status,
 appVerified:false,hardwareVerified:false,finishedAt:new Date().toISOString()}
writeFileSync(join(directory,'result.json'),JSON.stringify(result,null,2)+'\n')
console.log(readFileSync(join(directory,'checks.txt'),'utf8'))
console.log(JSON.stringify(result,null,2))
console.log('Evidence:',directory)
if(result.status!=='passed') process.exitCode=1
