import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Area, AreaChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import type { Bucket, Finding, Point, Session, Settings, Snapshot } from './types';
import { validRange, formatVolume, filterEvents } from './metrics';

export function useTask() {
  const [message,setMessage]=useState('');
  const [busy,setBusy]=useState(false);
  async function run<T>(command:string,args?:Record<string,unknown>):Promise<T|undefined> {
    setMessage('');setBusy(true);
    try {return await invoke<T>(command,args);}
    catch(e) {setMessage(String(e));return undefined;}
    finally {setBusy(false);}
  }
  return {run,message,setMessage,busy};
}
export const rate=(n:number|null|undefined)=>n==null?'—':n.toFixed(2);
export const ms=(n:number|null|undefined)=>n==null?'Unavailable':n.toFixed(1)+' ms';
export const volume=formatVolume;
export function Notice({text}:{text:string}) {return text?<div role="status" className="notice">{text}</div>:null;}
export function Row({label,value}:{label:string;value:React.ReactNode}) {
  return <div className="row"><span>{label}</span><b>{value}</b></div>;
}
export function Chart({data,mode}:{data:(Point|Bucket)[];mode:'rate'|'latency'}) {
  const points=data.map(p=>({...p,t:new Date(p.time).toLocaleTimeString([], {hour:'2-digit',minute:'2-digit',second:'2-digit'})}));
  if (!points.length) return <div className="empty">No measurements in this range.</div>;
  return <div className="chart"><ResponsiveContainer width="100%" height="100%">
    <AreaChart data={points}>
      <defs>
        <linearGradient id="chartblue" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stopColor="#45a6ff" stopOpacity=".35"/><stop offset="100%" stopColor="#45a6ff" stopOpacity=".02"/></linearGradient>
        <linearGradient id="chartcyan" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stopColor="#29dfd2" stopOpacity=".3"/><stop offset="100%" stopColor="#29dfd2" stopOpacity=".02"/></linearGradient>
      </defs>
      <CartesianGrid stroke="#35465b" vertical={false}/>
      <XAxis dataKey="t" stroke="#8292a6" tick={{fontSize:11}} minTickGap={70}/>
      <YAxis stroke="#8292a6" tick={{fontSize:11}} width={44}/>
      <Tooltip contentStyle={{background:'#172333',color:'#e5edf8',border:'1px solid #35455a',borderRadius:8}}/>
      <Area type="monotone" dataKey={mode==='rate'?'down':'latency'} name={mode==='rate'?'Download Mbps':'Endpoint ms'} stroke="#45a6ff" fill="url(#chartblue)" isAnimationActive={false} connectNulls={false}/>
      {mode==='rate'&&<Area type="monotone" dataKey="up" name="Upload Mbps" stroke="#29dfd2" fill="url(#chartcyan)" isAnimationActive={false} connectNulls={false}/>}
    </AreaChart>
  </ResponsiveContainer></div>;
}
export function Findings({items}:{items:Finding[]}) {
  return <div className="panel"><h2>Diagnostic findings</h2>
    {!items.length&&<p>No current threshold finding. Review the timeline or run connection diagnostics.</p>}
    {items.map((f,i)=><details className="finding" key={i}><summary>{f.symptom}</summary>
      <Row label="Supporting measurements" value={f.evidence}/>
      <Row label="Possible explanation" value={f.possibility}/>
      <Row label="Confidence" value={f.confidence+' · heuristic'}/>
      <p>{f.action}</p><small>{f.limitation}</small>
    </details>)}
  </div>;
}
export function Monitor({s,mode}:{s:Snapshot;mode:'overview'|'live'|'gaming'}) {
  const task=useTask();
  const [name,setName]=useState('Gaming session');
  const [summary,setSummary]=useState<Record<string,unknown>|null>(null);
  const [daily,setDaily]=useState<[number,number]|null>(null);
  const [chartMode,setChartMode]=useState<'rate'|'latency'>(mode==='gaming'?'latency':'rate');
  useEffect(()=>{
    const refresh=()=>void invoke<[number,number]>('usage_today').then(setDaily).catch(()=>{});
    refresh();const timer=setInterval(refresh,30000);return()=>clearInterval(timer);
  },[]);
  const p=s.point;
  const stats=mode==='gaming'
    ? [['Endpoint latency',rate(p.latency),'ms'],['Jitter',rate(s.stats.jitter),'ms'],['Timeout rate',rate(s.stats.timeout_percent),'%'],['Background download',rate(p.down),'Mbps']]
    : [['Download',rate(p.down),'Mbps'],['Upload',rate(p.up),'Mbps'],['Endpoint latency',rate(p.latency),'ms'],['Timeout rate',rate(s.stats.timeout_percent),'%']];
  const adapter=p.adapters.find(a=>a.name===p.adapter);
  async function end() {const result=await task.run<Record<string,unknown>>('end_session');if(result)setSummary(result);}
  return <>
    <div className="stats">{stats.map(([n,v,u],i)=><article className="stat" key={n}>
      <div className={'staticon s'+i}>{['↓','↑','⌁','◌'][i]}</div><div><small>{n}</small><strong>{v} <em>{u}</em></strong></div>
    </article>)}</div>
    <div className="panel">
      <div className="panelhead"><div><h2>{chartMode==='rate'?'Network activity':'Endpoint latency'}</h2><p>Latest {s.history.length} samples · {s.settings.interval}s interval</p></div>
        <div className="actions compact-actions"><button onClick={()=>setChartMode('rate')}>Rates</button><button onClick={()=>setChartMode('latency')}>Latency</button></div>
      </div>
      <Chart data={chartMode==='latency'?s.history.filter(h=>h.target===s.settings.target):s.history} mode={chartMode}/>
      <div className="legend"><span>● {chartMode==='rate'?'Download':'Endpoint latency'}</span>{chartMode==='rate'&&<span>● Upload</span>}</div>
    </div>
    <div className="twocol">
      <div className="panel"><h2>Connection details</h2>
        <Row label="Adapter" value={p.adapter||'Unavailable'}/>
        <Row label="Connection type" value={adapter?.kind||'Unavailable'}/>
        <Row label="Route status" value={p.status||'Waiting'}/>
        <Row label="Link speed" value={adapter?.link_mbps==null?'Unavailable':adapter.link_mbps.toFixed(0)+' Mbps'}/>
        <Row label="Wi-Fi signal" value={p.wifi_signal==null?'Unavailable':p.wifi_signal+'%'} />
        <Row label="Addresses" value={adapter?.addresses.join(', ')||'Unavailable'}/>
        <Row label="Gateway" value={adapter?.gateways.join(', ')||'Unavailable'}/>
        <Row label="DNS servers" value={adapter?.dns.join(', ')||'Unavailable'}/>
        <Row label="Probe target" value={s.settings.target}/>
      </div>
      <div className="panel"><h2>Measurement summary</h2>
        <Row label="Median / p95" value={ms(s.stats.median)+' / '+ms(s.stats.p95)}/>
        <Row label="Minimum / maximum" value={ms(s.stats.min)+' / '+ms(s.stats.max)}/>
        <Row label="Mean / jitter" value={ms(s.stats.mean)+' / '+ms(s.stats.jitter)}/>
        <Row label="ICMP replies" value={s.stats.successes+' / '+s.stats.attempts}/>
        <Row label="Peak down / up" value={rate(s.stats.peak_down)+' / '+rate(s.stats.peak_up)+' Mbps'}/>
        <Row label="App session down / up" value={volume(s.session_rx)+' / '+volume(s.session_tx)}/>
        <Row label="Today UTC down / up" value={daily?volume(daily[0])+' / '+volume(daily[1]):'Unavailable'}/>
        <small>Interface usage includes local traffic and may differ from ISP billing.</small>
      </div>
    </div>
    {mode==='gaming'&&<div className="panel"><h2>Gaming session</h2>
      <p>Measurements describe the selected diagnostic endpoint. They do not reveal in-game server latency.</p>
      {s.active_session_started!=null&&<p>Session duration {Math.floor(Math.max(0,Date.now()-s.active_session_started)/1000)} seconds</p>}
      {s.active_session==null?<div className="actions"><input value={name} onChange={e=>setName(e.target.value)} aria-label="Session name"/>
        <button disabled={task.busy||!name.trim()} onClick={()=>void task.run('start_session',{name})}>Start session</button></div>
      :<div className="actions"><span className="live">Session active</span><button onClick={()=>void end()}>End and summarize</button></div>}
      <div className="actions"><button onClick={()=>void task.run('open_compact')}>Open always-on-top monitor</button></div>
      {summary&&<pre>{JSON.stringify(summary,null,2)}</pre>}
      <Notice text={task.message}/>
    </div>}
    {mode==='gaming'&&<div className="panel"><h2>Recent network events</h2>
      {s.events.length?s.events.slice(-5).reverse().map(([t,e],i)=><div className="event" key={i}><span className="dot"/><div>{e}<small>{new Date(t).toLocaleString()}</small></div></div>):<p>No recent events.</p>}
    </div>}
    {mode==='gaming'&&<Findings items={s.findings}/>}
  </>;
}
function localInput(t:number) {
  const d=new Date(t);return new Date(t-d.getTimezoneOffset()*60000).toISOString().slice(0,16);
}
export function HistoryPanel() {
  const [from,setFrom]=useState(localInput(Date.now()-3600000));
  const [to,setTo]=useState(localInput(Date.now()));
  const [data,setData]=useState<Bucket[]>([]);
  const [mode,setMode]=useState<'rate'|'latency'>('rate');
  const task=useTask();
  async function load() {
    const since=new Date(from).getTime(),until=new Date(to).getTime();
    if(!validRange(since,until)){task.setMessage('Choose a valid range of up to 365 days.');return;}
    const result=await task.run<Bucket[]>('history_query',{since,until});
    if(result)setData(result);
  }
  useEffect(()=>{void load();
  },[]);
  return <div className="panel"><h2>Historical measurements</h2>
    <div className="actions"><label>From <input type="datetime-local" value={from} onChange={e=>setFrom(e.target.value)}/></label>
      <label>To <input type="datetime-local" value={to} onChange={e=>setTo(e.target.value)}/></label>
      <button onClick={()=>void load()}>Load range</button><button onClick={()=>setMode(mode==='rate'?'latency':'rate')}>Show {mode==='rate'?'latency':'rates'}</button>
    </div>
    <Notice text={task.message}/><Chart data={data} mode={mode}/>
    <p>Long ranges use time buckets. Latency follows the current diagnostic target.</p>
  </div>;
}
export function Timeline() {
  const [events,setEvents]=useState<[number,string][]>([]);
  const [filter,setFilter]=useState('');const [label,setLabel]=useState('');
  const task=useTask();
  async function refresh(){const v=await task.run<[number,string][]>('event_history',{since:Date.now()-30*86400000});if(v)setEvents(v);}
  useEffect(()=>{void refresh();
  },[]);
  async function mark(){await task.run('mark',{label});setLabel('');await refresh();}
  return <div className="panel"><h2>Connection events</h2>
    <div className="actions"><input value={filter} onChange={e=>setFilter(e.target.value)} placeholder="Filter events"/>
      <button onClick={()=>void refresh()}>Refresh</button></div>
    <div className="actions"><input value={label} onChange={e=>setLabel(e.target.value)} placeholder="Mark a call or connection change"/>
      <button disabled={!label.trim()} onClick={()=>void mark()}>Mark event</button></div>
    <Notice text={task.message}/>
    {filterEvents(events,filter).map(([t,e],i)=><div className="event" key={i}><span className="dot"/><div>{e}<small>{new Date(t).toLocaleString()}</small></div></div>)}
    {!events.length&&<p>No recorded events in the last 30 days.</p>}
  </div>;
}
export function Reports() {
  const task=useTask();
  const [sessions,setSessions]=useState<Session[]>([]);
  const [privateData,setPrivateData]=useState(false);
  const [days,setDays]=useState(1);
  const [left,setLeft]=useState('');const [right,setRight]=useState('');
  useEffect(()=>{void invoke<Session[]>('session_list').then(setSessions).catch(()=>{});},[]);
  async function exportFile(format:string) {
    const path=await task.run<string|null>('export_report',{format,since:Date.now()-days*86400000,includePrivate:privateData});
    if(path)task.setMessage('Saved '+path);
  }
  const select=(v:string,set:(v:string)=>void)=><select value={v} onChange={e=>set(e.target.value)}><option value="">Choose session</option>{sessions.map(x=><option key={x.id} value={x.id}>{x.name} · {new Date(x.started).toLocaleDateString()}</option>)}</select>;
  return <>
    <div className="panel"><h2>Export and print</h2><p>Reports omit adapter names and event text by default. CSV contains numeric measurements only.</p>
      <div className="actions"><label>Last days <input type="number" min="1" max="365" value={days} onChange={e=>setDays(Math.max(1,Math.min(365,+e.target.value)))}/></label></div>
      <label><input type="checkbox" checked={privateData} onChange={e=>setPrivateData(e.target.checked)}/> Include private adapter names and event text in JSON</label>
      <div className="actions"><button onClick={()=>void exportFile('json')}>Export JSON</button><button onClick={()=>void exportFile('csv')}>Export CSV</button><button onClick={()=>window.print()}>Print view</button></div>
      <Notice text={task.message}/>
    </div>
    <HistoryPanel/>
    <div className="panel"><h2>Compare saved sessions</h2><div className="actions">{select(left,setLeft)}{select(right,setRight)}</div>
      <div className="twocol">{[left,right].map((id,i)=><div key={i}>{id&&<pre>{JSON.stringify(sessions.find(x=>String(x.id)===id)?.summary??'Session summary unavailable',null,2)}</pre>}</div>)}</div>
    </div>
  </>;
}
export function Preferences({s,onSettings}:{s:Snapshot;onSettings:(s:Settings)=>void}) {
  const [draft,setDraft]=useState(s.settings);
  const [names,setNames]=useState<string[]>([]);const [name,setName]=useState('');
  const [size,setSize]=useState<number|null>(null);const task=useTask();
  const [startup,setStartup]=useState(false);
  const update=<K extends keyof Settings>(key:K,value:Settings[K])=>setDraft(d=>({...d,[key]:value}));
  const refresh=()=>{void invoke<string[]>('profiles').then(setNames).catch(()=>{});void invoke<number>('database_size').then(setSize).catch(()=>{});};
  useEffect(()=>{refresh();void invoke<boolean>('startup_enabled').then(setStartup).catch(()=>{});},[]);
  async function save() {const result=await task.run<null>('save_settings',{settings:draft});if(result!==undefined)onSettings(draft);}
  async function reset() {
    if(!window.confirm('Restore monitoring preferences to their defaults? Stored history and Windows startup are unchanged.'))return;
    const settings=await task.run<Settings>('restore_defaults');
    if(settings){setDraft(settings);onSettings(settings);task.setMessage('Monitoring preferences restored.');}
  }
  async function saveProfile(){const result=await task.run<null>('save_settings',{settings:draft});if(result===undefined)return;onSettings(draft);await task.run('save_profile',{name});setName('');refresh();}
  async function changeStartup(enabled:boolean) {
    if(!window.confirm(enabled?'Start NetSense in the system tray when you sign in to Windows?':'Remove NetSense from Windows startup?'))return;
    const result=await task.run<null>('set_startup',{enabled,confirmed:true});
    if(result!==undefined)setStartup(enabled);
  }
  async function apply(name:string){await task.run('apply_profile',{name});const snap=await task.run<Snapshot>('snapshot');if(snap){setDraft(snap.settings);onSettings(snap.settings);}}
  async function maintenance(command:string) {
    if(command!=='backup_database'&&!window.confirm(command==='delete_history'?'Delete all stored measurements, sessions and events?':'Restore a backup? A safety copy of the current database will be created.'))return;
    const result=await task.run<string|null>(command,command==='backup_database'?undefined:{confirmed:true});
    if(result)task.setMessage('Completed. '+result);else if(command==='delete_history')task.setMessage('History deleted.');
    refresh();
  }
  return <>
    <div className="panel settings"><h2>Monitoring preferences</h2>
      <label>Probe target <input value={draft.target} onChange={e=>update('target',e.target.value)}/></label>
      <label>Adapter <select value={draft.adapter} onChange={e=>update('adapter',e.target.value)}><option value="">Route to 1.1.1.1</option>{s.point.adapters.map(a=><option key={a.index} value={a.name}>{a.name} · {a.kind}</option>)}</select></label>
      <label>Sampling interval (seconds) <input type="number" min="2" max="30" value={draft.interval} onChange={e=>update('interval',+e.target.value)}/></label>
      <label>Latency warning (ms) <input type="number" min="1" max="5000" value={draft.threshold} onChange={e=>update('threshold',+e.target.value)}/></label>
      <label>External and gateway probes <input type="checkbox" checked={draft.external} onChange={e=>update('external',e.target.checked)}/></label>
      <label>Monitor Wi-Fi signal <input type="checkbox" checked={draft.wifi_monitor} onChange={e=>update('wifi_monitor',e.target.checked)}/></label>
      <small>Windows may request location permission to read wireless details.</small>
      <label>Close to tray and keep monitoring <input type="checkbox" checked={draft.background} onChange={e=>update('background',e.target.checked)}/></label>
      <label>Start with Windows <input type="checkbox" checked={startup} onChange={e=>void changeStartup(e.target.checked)}/></label>
      <label>Theme <select value={draft.theme} onChange={e=>update('theme',e.target.value)}><option value="dark">Dark</option><option value="light">Light</option><option value="system">System</option></select></label>
      <label>Retention (days) <input type="number" min="1" max="365" value={draft.retention} onChange={e=>update('retention',+e.target.value)}/></label>
      <label>Database data budget (MB) <input type="number" min="32" max="4096" value={draft.max_db_mb} onChange={e=>update('max_db_mb',+e.target.value)}/></label>
      <label>Session data warning (MB, optional) <input type="number" min="1" value={draft.data_limit_mb??''} onChange={e=>update('data_limit_mb',e.target.value?+e.target.value:null)}/></label>
      <label>Traffic warning (Mbps, optional) <input type="number" min="1" max="100000" value={draft.bandwidth_threshold_mbps??''} onChange={e=>update('bandwidth_threshold_mbps',e.target.value?+e.target.value:null)}/></label>
      <label>Metered mode blocks bandwidth tests <input type="checkbox" checked={draft.metered_mode} onChange={e=>update('metered_mode',e.target.checked)}/></label>
      <label>Windows notifications <input type="checkbox" checked={draft.notifications} onChange={e=>update('notifications',e.target.checked)}/></label>
      <label>Quiet during sessions <input type="checkbox" checked={draft.quiet_during_sessions} onChange={e=>update('quiet_during_sessions',e.target.checked)}/></label>
      <label>Alert cooldown (seconds) <input type="number" min="60" max="3600" value={draft.cooldown_seconds} onChange={e=>update('cooldown_seconds',+e.target.value)}/></label>
      <div className="actions"><button onClick={()=>void save()}>Save settings</button><button onClick={()=>void reset()}>Restore defaults</button><button onClick={()=>void task.run('test_notification')}>Test notification</button></div>
      <Notice text={task.message}/>
    </div>
    <div className="panel"><h2>Network profiles</h2><p>Save the current preferences for gaming, classes or hotspot monitoring.</p>
      <div className="actions"><input value={name} onChange={e=>setName(e.target.value)} placeholder="Profile name"/><button disabled={!name.trim()} onClick={()=>void saveProfile()}>Save profile</button></div>
      {names.map(n=><div className="row" key={n}><span>{n}</span><div className="actions compact-actions"><button onClick={()=>void apply(n)}>Apply</button><button onClick={()=>void task.run('delete_profile',{name:n}).then(refresh)}>Delete</button></div></div>)}
    </div>
    <div className="panel"><h2>Database maintenance</h2><p>Database and journal size {size==null?'Unavailable':volume(size)}. Backups contain private local history.</p>
      <div className="actions"><button onClick={()=>void maintenance('backup_database')}>Back up</button><button onClick={()=>void maintenance('restore_database')}>Restore</button><button onClick={()=>void maintenance('delete_history')}>Delete history</button></div>
    </div>
  </>;
}
