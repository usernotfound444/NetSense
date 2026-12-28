import { spawn, execFileSync } from 'node:child_process';
import { createServer } from 'node:net';
import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { availableParallelism } from 'node:os';
import { createFixture } from './speed-fixture.mjs';

const exe=resolve(process.argv[2]||'src-tauri/target/release/netsense.exe');
const out=resolve(process.argv[3]||'.qa-results');
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
function ps(script,extra={}) {
  return execFileSync('powershell.exe',['-NoProfile','-NonInteractive','-Command',script],
    {encoding:'utf8',windowsHide:true,env:{...process.env,...extra},maxBuffer:2_000_000}).trim();
}
if(ps("if (Get-Process netsense -ErrorAction SilentlyContinue) {'running'}") === 'running')
  throw new Error('Close the existing NetSense instance before running isolated QA.');
await mkdir(out,{recursive:true});
const server=createServer();
await new Promise(r=>server.listen(0,'127.0.0.1',r));
const port=server.address().port;
await new Promise(r=>server.close(r));
const data=await mkdtemp(join(out,'data-'));
let fixture=null;
let fixtureError=null;
try {fixture=await createFixture(out);} catch(e){fixtureError=String(e.message);}
const start=performance.now();
const child=spawn(exe,['--data-dir',data],{stdio:'ignore',env:{...process.env,
  NETSENSE_QA_FILES:'1',
  ...(fixture?{NETSENSE_TEST_CA:fixture.cert}:{}),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port}});
let socket;
try {
  let page;
  for(let i=0;i<120&&!page;i++) {
    if(child.exitCode!==null)throw new Error('Application exited: '+child.exitCode);
    try {
      const pages=await (await fetch('http://127.0.0.1:'+port+'/json/list')).json();
      page=pages.find(p=>p.type==='page'&&p.webSocketDebuggerUrl);
    } catch {}
    if(!page)await sleep(500);
  }
  if(!page)throw new Error('WebView debugging endpoint did not become available.');
  socket=new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r,j)=>{socket.onopen=r;socket.onerror=j;});
  let next=0;const pending=new Map();
  socket.onmessage=e=>{const m=JSON.parse(e.data);if(m.id&&pending.has(m.id)){
    const {resolve,reject,timer}=pending.get(m.id);clearTimeout(timer);pending.delete(m.id);
    if(m.error)reject(new Error(m.error.message));else resolve(m.result);
  }};
  function cdp(method,params={}) {
    const id=++next;return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>{pending.delete(id);reject(new Error('WebView command timed out: '+method));},60000);
      pending.set(id,{resolve,reject,timer});socket.send(JSON.stringify({id,method,params}));
    });
  }
  async function evaluate(expression) {
    const r=await cdp('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});
    if(r.exceptionDetails)throw new Error(r.exceptionDetails.text);
    return r.result.value;
  }
  const invoke=(name,args={})=>evaluate('window.__TAURI_INTERNALS__.invoke('+JSON.stringify(name)+','+JSON.stringify(args)+')');
  let ready=false;
  for(let i=0;i<60&&!ready;i++) {ready=await evaluate("document.body.innerText.includes('Overview')");if(!ready)await sleep(500);}
  if(!ready)throw new Error('The application UI did not render.');
  const startupMs=performance.now()-start;
  await sleep(5000);
  const snap=await invoke('snapshot');
  const dns=await invoke('dns_test',{target:'example.com'}).then(()=>true,()=>false);
  let dnsReference=null;
  try {dnsReference=Number(ps("(Resolve-DnsName example.com -Type A -ErrorAction Stop | Where-Object {$_.Type -eq 'A'}).Count"));} catch {}
  const dbStart=await invoke('database_size');
  let speed=null;
  if(fixture) {
    try {const r=await invoke('run_speed_test',{downloadUrl:fixture.base+'/download',uploadUrl:fixture.base+'/upload'});
      speed={loopback_download_mbps:r.download_mbps,loopback_upload_mbps:r.upload_mbps,
        loaded_download_samples:r.download_ms.length,loaded_upload_samples:r.upload_ms.length};}
    catch(e){speed={error:String(e)};}
  }
  const adapter=snap.point.adapters.find(a=>a.name===snap.point.adapter);
  let counters=null;
  if(adapter) {
    try {
      const read=()=>JSON.parse(ps("Get-NetAdapterStatistics -Name $env:NETSENSE_QA_ADAPTER | Select-Object ReceivedBytes,SentBytes | ConvertTo-Json -Compress",
        {NETSENSE_QA_ADAPTER:adapter.name}));
      const before=read();
      await sleep((snap.settings.interval+1)*1000);
      const point=(await invoke('snapshot')).point;
      const after=read();
      const rx=point.adapters.find(a=>a.name===adapter.name);
      if(rx)counters={received_bracketed:rx.received>=Number(before.ReceivedBytes)&&rx.received<=Number(after.ReceivedBytes),
        sent_bracketed:rx.sent>=Number(before.SentBytes)&&rx.sent<=Number(after.SentBytes),
        received_difference_from_after:Number(after.ReceivedBytes)-rx.received,
        sent_difference_from_after:Number(after.SentBytes)-rx.sent,
        note:'Windows counters bracket a newer app sample. Traffic between reads contributes to the difference.'};
    }catch{}
  }
  let pingReference=null;
  try {
    pingReference=JSON.parse(ps("$a=Test-Connection -ComputerName $env:NETSENSE_QA_TARGET -Count 3 -ErrorAction SilentlyContinue | Select-Object -ExpandProperty ResponseTime; ConvertTo-Json -Compress -InputObject @($a)",
      {NETSENSE_QA_TARGET:snap.settings.target}));
  } catch {}
  async function screenshot(name) {
    const mask=await evaluate("(()=>{let s=document.getElementById('qa-redact');if(!s){s=document.createElement('style');s.id='qa-redact';s.textContent='.row b{overflow-wrap:anywhere}';document.head.append(s)};document.querySelectorAll('.row').forEach(r=>{if(/^(Adapter|Addresses|Gateway|DNS servers|Probe target)$/.test(r.firstElementChild?.textContent||'')){r.lastElementChild.textContent='[redacted]'}});return true})()");
    if(!mask)throw new Error('Screenshot redaction failed.');
    const shot=await cdp('Page.captureScreenshot',{format:'png'});
    await writeFile(join(out,name+'.png'),Buffer.from(shot.data,'base64'));
  }
  await screenshot('overview');
  await evaluate("Array.from(document.querySelectorAll('nav button')).find(b=>b.innerText==='Gaming').click()");
  await sleep(800);await screenshot('gaming');
  async function processes() {
    const script="$p=Get-CimInstance Win32_Process; $ids=@([int]$env:NETSENSE_QA_PID); do {$old=$ids.Count; $ids+=@($p | Where-Object {$ids -contains [int]$_.ParentProcessId} | ForEach-Object {[int]$_.ProcessId} | Where-Object {$ids -notcontains $_})} while($ids.Count -gt $old); @($p | Where-Object {$ids -contains [int]$_.ProcessId} | Select-Object ProcessId,Name,UserModeTime,KernelModeTime,WorkingSetSize,PrivatePageCount) | ConvertTo-Json -Compress";
    return JSON.parse(ps(script,{NETSENSE_QA_PID:String(child.pid)}));
  }
  async function measure() {
    const a=await processes();const t=performance.now();await sleep(10000);const b=await processes();const seconds=(performance.now()-t)/1000;
    const before=new Map(a.map(x=>[x.ProcessId,Number(x.UserModeTime)+Number(x.KernelModeTime)]));
    const ticks=b.reduce((sum,x)=>sum+Math.max(0,Number(x.UserModeTime)+Number(x.KernelModeTime)-(before.get(x.ProcessId)??0)),0);
    const cores=ticks/1e7/seconds;
    return {seconds,cpu_core_equivalents:cores,cpu_machine_percent:cores/availableParallelism()*100,
      native_working_set_bytes:b.filter(x=>x.Name.toLowerCase()==='netsense.exe').reduce((v,x)=>v+Number(x.WorkingSetSize),0),
      process_tree_working_set_bytes:b.reduce((v,x)=>v+Number(x.WorkingSetSize),0),
      webview_processes:b.filter(x=>x.Name.toLowerCase()==='msedgewebview2.exe').length};
  }
  await evaluate("Array.from(document.querySelectorAll('header button')).find(b=>b.innerText.includes('Pause')).click()");
  await sleep(1000);const idle=await measure();
  await evaluate("Array.from(document.querySelectorAll('header button')).find(b=>b.innerText.includes('Resume')).click()");
  await sleep(1000);const active=await measure();
  const notified=await invoke('test_notification').then(()=>true,()=>false);
  await invoke('mark',{label:'QA synthetic event'});
  const sessionId=await invoke('start_session',{name:'QA synthetic session'});
  await sleep(2500);
  const sessionSummary=await invoke('end_session');
  const sessions=await invoke('session_list');
  const stages=await invoke('run_diagnostics');
  const history=await invoke('history_query',{since:Date.now()-3600000,until:Date.now()});
  const events=await invoke('event_history',{since:Date.now()-3600000});
  const beforeRestore=await invoke('snapshot');
  await invoke('export_report',{format:'json',since:Date.now()-3600000,includePrivate:false});
  await invoke('export_report',{format:'csv',since:Date.now()-3600000,includePrivate:false});
  await invoke('backup_database');
  const safety=await invoke('restore_database',{confirmed:true});
  const json=JSON.parse(await readFile(join(data,'qa-report.json'),'utf8'));
  const csv=await readFile(join(data,'qa-report.csv'),'utf8');
  const restored=await invoke('session_list');
  const reports={json_exported:json.private_details_included===false&&json.adapter_names.length===0,
    csv_exported:csv.startsWith('timestamp_ms,'),backup_restored:!!safety&&restored.some(s=>s.id===sessionId)};
  const apps=await invoke('windows_info',{kind:'apps'}).then(v=>!!v,()=>false);
  const wifi=await invoke('wifi_status').then(v=>({available:true,connections:v.length}),()=>({available:false}));
  let compact=false,background=false,singleInstance=false;
  try {
    await invoke('open_compact');
    const closeCompact=`Add-Type -TypeDefinition '
      using System; using System.Text; using System.Runtime.InteropServices;
      public class NetSenseQaWindows {
        public delegate bool Callback(IntPtr h, IntPtr l);
        [DllImport("user32.dll")] public static extern bool EnumWindows(Callback cb, IntPtr l);
        [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
        [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
        public static bool Close(uint pid) {
          bool found=false;
          EnumWindows((h,l)=>{uint p;GetWindowThreadProcessId(h,out p);var s=new StringBuilder(128);GetWindowText(h,s,128);
            if(p==pid&&s.ToString()=="NetSense monitor"){found=true;PostMessage(h,0x10,IntPtr.Zero,IntPtr.Zero);}return true;
          },IntPtr.Zero);return found;
        }
      }'; [NetSenseQaWindows]::Close([uint32]$env:NETSENSE_QA_PID)`;
    for(let i=0;i<10&&!compact;i++) {
      compact=ps(closeCompact,{NETSENSE_QA_PID:String(child.pid)})==='True';
      if(!compact)await sleep(500);
    }
    await invoke('save_settings',{settings:{...snap.settings,background:true}});
    const before=(await invoke('snapshot')).point.time;
    ps("Get-Process -Id ([int]$env:NETSENSE_QA_PID) | ForEach-Object {$_.CloseMainWindow()}",
      {NETSENSE_QA_PID:String(child.pid)});
    await sleep((snap.settings.interval+2)*1000);
    const after=(await invoke('snapshot')).point.time;
    background=child.exitCode===null&&after>before;
    const second=spawn(exe,['--data-dir',data],{stdio:'ignore'});
    singleInstance=await new Promise(r=>{second.on('exit',code=>r(code===0));setTimeout(()=>r(false),10000).unref();});
  } finally {
    await invoke('save_settings',{settings:snap.settings});
  }
  let persisted=false;
  try {
    const {DatabaseSync}=await import('node:sqlite');
    const db=new DatabaseSync(join(data,'netsense.db'),{readOnly:true});
    persisted=!!db.prepare('SELECT id FROM sessions WHERE id=? AND summary IS NOT NULL').get(sessionId)
      && !!db.prepare("SELECT time FROM events WHERE detail='QA synthetic event'").get();
    db.close();
  } catch {}
  const dbBytes=await invoke('database_size');
  const final=await invoke('snapshot');
  const windowSamples=beforeRestore.history.filter(p=>p.time>=snap.point.time);
  const attempts=windowSamples.filter(p=>p.probe_attempted).length;
  const replies=windowSamples.filter(p=>p.latency!=null).length;
  const gatewayReplies=windowSamples.filter(p=>p.gateway_latency!=null).length;
  const result={startup_ms:startupMs,adapter_detected:!!adapter,app_latency_ms:snap.point.latency,
    independent_ping_ms:pingReference,dns_ok:dns,independent_dns_a_records:dnsReference,
    observed_download_mbps:final.point.down,observed_upload_mbps:final.point.up,
    counter_comparison:counters,paused:idle,monitoring:active,
    notification_api_accepted:notified,database_bytes:dbBytes,database_growth_bytes:dbBytes-dbStart,
    session_completed:!!sessionSummary&&sessions.some(s=>s.id===sessionId&&s.ended!=null),
    session_metrics_verified:!!sessionSummary?.latency_histogram&&'timeout_percent' in sessionSummary&&
      'connection_interruptions' in sessionSummary&&Array.isArray(sessionSummary.findings),
    history_buckets:history.length,marked_event_persisted:events.some(e=>e[1]==='QA synthetic event'),
    sqlite_persistence_verified:persisted,diagnostic_stages:stages.map(s=>({name:s.name,status:s.status})),
    report_and_backup:reports,
    application_connection_view:apps,wifi,compact_window:compact,background_monitoring:background,single_instance:singleInstance,
    local_tls_speed_fixture:speed,fixture_error:fixtureError,
    estimated_icmp_ipv4_bytes_lower_bound:36*(attempts+replies+2*gatewayReplies),
    notes:['CPU samples include the app and its WebView2 descendants. Working sets may double-count shared pages.',
      'Notification API acceptance does not prove a toast was displayed.',
      'ICMP estimate assumes 8 payload bytes plus IPv4 and ICMP headers. It excludes DNS, link overhead and gateway timeouts.',
      'The speed fixture uses loopback TLS and does not measure internet throughput.',
      'Screenshots redact adapter and address fields. Network interruption and installer tests are separate.']};
  await writeFile(join(out,'results.json'),JSON.stringify(result,null,2));
  console.log(JSON.stringify(result,null,2));
} finally {
  if(socket)socket.close();
  if(child.exitCode===null) {
    try {ps("Get-Process -Id ([int]$env:NETSENSE_QA_PID) | ForEach-Object {$_.CloseMainWindow()}",{NETSENSE_QA_PID:String(child.pid)});} catch {}
    for(let i=0;i<30&&child.exitCode===null;i++)await sleep(300);
    if(child.exitCode===null)child.kill();
  }
  if(fixture)await fixture.close();
}
