#!/usr/bin/env node
import { execFileSync } from 'node:child_process'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import { resolve } from 'node:path'
import { checkedBuild } from './target.mjs'
const require=createRequire(import.meta.url)
const command=(name,args)=>{
  try { return execFileSync(name,args,{encoding:'utf8',windowsHide:true,timeout:15000,stdio:['ignore','pipe','pipe']}).trim().split(/\r?\n/)[0]||null }
  catch {return null}
}

export function environment() {
  const script = `$ErrorActionPreference = 'Stop'
  $clients = @('HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\*','HKCU:\\Software\\Microsoft\\EdgeUpdate\\Clients\\*','HKLM:\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\*')
  Get-ItemProperty -Path $clients -ErrorAction SilentlyContinue | Where-Object {$_.name -like '*WebView2*'} | Select-Object -ExpandProperty pv -First 1`
  const [major,minor]=process.versions.node.split('.').map(Number)
  const checks = {
    node: major>22 || (major===22&&minor>=12) ? process.version : null,
    git: command('git',['--version']),
    githubCli:command('gh',['--version']),
    webview2:command('powershell.exe',['-NoProfile','-NonInteractive','-Command',script]),
    playwright:null
  }
  try {
    const {chromium}=require('playwright-core')
    if(typeof chromium.connectOverCDP==='function') checks.playwright=require('playwright-core/package.json').version
  }catch{}
  const development={rust:command('rustc',['-V']),cargo:command('cargo',['-V'])}
  let desktop
  try { desktop={status:'TARGET_SELECTED',...checkedBuild()} }
  catch(err){ desktop={status:err.code==='WAITING_FOR_APP'?err.code:'INVALID_TARGET',reason:err.message} }
  const missing=Object.keys(checks).filter(k=>!checks[k])
  return {status:missing.length?'MISSING_TOOLS':'ENV_READY',checks,missing,development,desktop,appVerified:false,hardwareVerified:false}
}
if (resolve(process.argv[1])===fileURLToPath(import.meta.url)){
 const result=environment()
 console.log(JSON.stringify(result,null,2))
 if(result.missing.length)process.exitCode=1
}
